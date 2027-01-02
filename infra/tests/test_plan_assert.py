"""Kiểm plan_assert.py: fixture đạt và biến thể không đạt cho từng rule.

Chạy: python3 -I -m unittest discover -s infra/tests  (pytest cũng chạy được).
"""
import copy
import importlib.util
import json
import subprocess
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPT = HERE / "plan_assert.py"
PASS = HERE / "fixtures" / "pass_staging.json"

spec = importlib.util.spec_from_file_location("plan_assert", SCRIPT)
plan_assert = importlib.util.module_from_spec(spec)
spec.loader.exec_module(plan_assert)

D = "staging.literaw.example"


class PlanCase(unittest.TestCase):
    def setUp(self):
        self.plan = json.loads(PASS.read_text(encoding="utf-8"))

    def find(self, type_, name):
        return next(r for r in self.plan["resource_changes"] if r["type"] == type_ and r["name"] == name)

    def after(self, type_, name):
        return self.find(type_, name)["change"]["after"]

    def drop(self, type_, name):
        self.plan["resource_changes"].remove(self.find(type_, name))

    def add(self, type_, name, after, sensitive=None):
        self.plan["resource_changes"].append({
            "address": f"{type_}.{name}", "mode": "managed", "type": type_, "name": name,
            "change": {"actions": ["create"], "before": None, "after": after,
                       "after_sensitive": sensitive or {}},
        })

    def check(self, env="staging", **kw):
        return plan_assert.check(self.plan, env, **kw)

    def assertViolation(self, needle, **kw):
        errors = self.check(**kw)
        self.assertTrue(any(needle in e for e in errors), f"không thấy {needle!r} trong {errors}")


class PassingPlan(PlanCase):
    # TC-INT-INFRA-003
    def test_fixture_passes(self):
        self.assertEqual(self.check(), [])

    # TC-INT-INFRA-002
    def test_domain_variable_drives_every_hostname(self):
        text = PASS.read_text(encoding="utf-8").replace(D, "other.example")
        self.plan = json.loads(text)
        self.assertEqual(self.check(), [])
        self.plan["variables"]["domain"]["value"] = D
        for needle in ("dl." + D, "models." + D, "updates." + D, "api." + D):
            self.assertViolation(needle)

    def test_env_mismatch(self):
        self.assertViolation("variables.env", env="prod")


class R2AndCdn(PlanCase):
    # TC-INT-INFRA-003
    def test_missing_and_extra_bucket(self):
        self.drop("cloudflare_r2_bucket", "models")
        self.add("cloudflare_r2_bucket", "x", {"name": "literaw-x-staging", "location": "apac"})
        self.assertViolation("literaw-models-staging")
        self.assertViolation("literaw-x-staging")

    # TC-INT-INFRA-003
    def test_bucket_location(self):
        self.after("cloudflare_r2_bucket", "models")["location"] = "weur"
        self.assertViolation("location")

    # TC-INT-INFRA-003
    def test_min_tls(self):
        self.after("cloudflare_r2_custom_domain", "releases")["min_tls"] = "1.0"
        self.assertViolation("min_tls")

    # TC-INT-INFRA-003
    def test_public_r2_dev(self):
        self.add("cloudflare_r2_managed_domain", "x",
                 {"bucket_name": "literaw-models-staging", "enabled": True})
        self.assertViolation("r2.dev")

    # TC-INT-INFRA-003
    def test_backup_bucket_has_no_domain(self):
        self.add("cloudflare_r2_custom_domain", "x", {
            "bucket_name": "literaw-d1-backup-staging", "domain": "b." + D, "enabled": True, "min_tls": "1.2"})
        self.assertViolation("b." + D)

    # TC-INT-INFRA-003
    def test_cache_rules(self):
        rules = self.after("cloudflare_ruleset", "cache_headers")["rules"]
        original = copy.deepcopy(rules)
        for i, needle in enumerate(("/stable/v", "/beta/v", "/models/", "/models.lock.json")):
            rules[:] = copy.deepcopy(original)
            del rules[i]
            self.assertViolation(needle)
        rules[:] = original
        rules[0]["expression"] = f'(http.host eq "dl.{D}")'
        self.assertViolation("immutable ngoài đường dẫn có phiên bản")

    # TC-INT-INFRA-003
    def test_lifecycle(self):
        releases = self.after("cloudflare_r2_bucket_lifecycle", "releases")["rules"]
        releases[0]["delete_objects_transition"]["condition"]["max_age"] = 60
        self.assertViolation("nightly/")
        releases[1]["conditions"]["prefix"] = ""
        self.assertViolation("stable/")
        self.drop("cloudflare_r2_bucket_lifecycle", "d1-backup")
        self.assertViolation("literaw-d1-backup-staging")

    # TC-INT-INFRA-003
    def test_models_never_expire(self):
        rules = copy.deepcopy(self.after("cloudflare_r2_bucket_lifecycle", "d1-backup")["rules"])
        self.add("cloudflare_r2_bucket_lifecycle", "x",
                 {"bucket_name": "literaw-models-staging", "rules": rules})
        self.assertViolation("literaw-models-staging")

    # TC-INT-INFRA-003
    def test_rate_limit(self):
        self.after("cloudflare_ruleset", "rate_limit")["rules"][0]["ratelimit"]["requests_per_period"] = 600
        self.assertViolation("rate limit")

    # TC-INT-INFRA-003
    def test_notifications(self):
        self.after("cloudflare_notification_policy", "worker-5xx")["enabled"] = False
        self.drop("cloudflare_notification_policy", "billing")
        self.assertViolation("worker-5xx")
        self.assertViolation("billing")


class Workers(PlanCase):
    # TC-INT-INFRA-003
    def test_script_route_binding_cron(self):
        self.after("cloudflare_workers_route", "license")["script"] = "literaw-update-staging"
        self.after("cloudflare_workers_script", "update")["bindings"].pop(0)
        self.after("cloudflare_workers_script", "license")["bindings"][2]["bucket_name"] = "literaw-models-staging"
        self.after("cloudflare_workers_cron_trigger", "backup")["schedules"] = []
        for needle in (f"api.{D}/*", "RELEASES", "BACKUP", "0 19 * * SUN"):
            self.assertViolation(needle)

    # TC-INT-INFRA-003
    def test_d1_and_kv(self):
        self.drop("cloudflare_d1_database", "licenses")
        self.drop("cloudflare_workers_kv_namespace", "config")
        self.assertViolation("literaw-licenses-staging")
        self.assertViolation("literaw-config-staging")

    # TC-INT-INFRA-004
    def test_license_logs_must_be_off(self):
        script = self.after("cloudflare_workers_script", "license")
        for patch in ({"logpush": True}, {"observability": {"enabled": True}},
                      {"observability": {"enabled": False, "logs": {"enabled": True}}},
                      {"tail_consumers": [{"service": "x"}]}):
            script.update({"logpush": False, "observability": {"enabled": False}, "tail_consumers": None})
            script.update(patch)
            self.assertViolation("logs")


class Sentry(PlanCase):
    # TC-INT-INFRA-006
    def test_project_key_alerts_output(self):
        self.after("sentry_project", "desktop")["platform"] = "javascript"
        self.drop("sentry_key", "desktop")
        self.drop("sentry_issue_alert", "new_issue")
        self.plan["planned_values"]["outputs"]["sentry_dsn"]["sensitive"] = False
        self.plan["variables"]["sentry_region"]["value"] = "mars"
        for needle in ("platform", "sentry_key", "2 alert", "sentry_dsn", "sentry_region"):
            self.assertViolation(needle)


class Secrets(PlanCase):
    # Giá trị giả, ghép lúc chạy để gitleaks không bắt trong mã nguồn.
    FAKE = (
        "-----BEGIN " + "PRIVATE KEY-----\nAAAA",
        "LRSK1-" + "A" * 32,
        "sntrys_" + "a" * 40,
        "cfut_" + "a" * 40,
        "AKIA" + "A" * 16,
    )

    # TC-INT-INFRA-004
    def test_secret_value_anywhere(self):
        for value in self.FAKE:
            self.setUp()
            self.after("cloudflare_workers_script", "update")["content"] = f"const k = `{value}`"
            errors = self.check()
            self.assertTrue(errors, value[:8])
            self.assertFalse(any(value in e for e in errors), "không được in giá trị secret")

    # TC-INT-INFRA-004
    def test_secret_attribute_name(self):
        self.add("cloudflare_x", "x", {"webhook_secret": "abc"})
        self.assertViolation("webhook_secret")

    # TC-INT-INFRA-004
    def test_sensitive_masked_attribute_is_allowed(self):
        self.add("cloudflare_x", "x", {"secret": "abc"}, sensitive={"secret": True})
        self.assertEqual(self.check(), [])

    # TC-INT-INFRA-004
    def test_hardcoded_secret_in_configuration(self):
        self.plan["configuration"] = {"provider_config": {"cloudflare": {"expressions": {
            "api_token": {"constant_value": "abc"}}}}}
        self.assertViolation("api_token")

    # TC-INT-INFRA-004
    def test_worker_secret_binding(self):
        bindings = self.after("cloudflare_workers_script", "license")["bindings"]
        bindings.append({"name": "ACTIVATION_SK", "type": "plain_text", "text": "x"})
        self.assertViolation("ACTIVATION_SK")
        bindings[-1] = {"name": "OTHER", "type": "secret_text", "text": "x"}
        self.assertViolation("OTHER")

    # TC-INT-INFRA-004
    def test_declared_input_variables_are_not_findings(self):
        self.plan["variables"]["cloudflare_api_token"] = {"value": self.FAKE[3]}
        self.assertEqual(self.check(), [])


class ProdDestroyGate(PlanCase):
    def setUp(self):
        text = PASS.read_text(encoding="utf-8").replace("staging", "prod")
        self.plan = json.loads(text)

    # TC-INT-INFRA-008
    def test_replace_or_destroy_is_blocked(self):
        self.assertEqual(self.check(env="prod"), [])
        for type_, name in (("cloudflare_r2_bucket", "models"), ("cloudflare_d1_database", "licenses"),
                            ("cloudflare_r2_custom_domain", "releases")):
            for actions in (["delete", "create"], ["create", "delete"], ["delete"]):
                self.setUp()
                change = self.find(type_, name)["change"]
                change["actions"] = actions
                if actions == ["delete"]:
                    change["after"] = None
                self.assertViolation("infra-destroy-approved", env="prod")

    # TC-INT-INFRA-008
    def test_label_approval_lifts_only_the_gate(self):
        self.find("cloudflare_r2_bucket", "models")["change"]["actions"] = ["delete", "create"]
        self.assertEqual(self.check(env="prod", destroy_approved=True), [])


class Cli(unittest.TestCase):
    def run_script(self, *args, stdin=None):
        return subprocess.run([sys.executable, "-I", str(SCRIPT), *args],
                              input=stdin, capture_output=True, text=True, check=False)

    # TC-INT-INFRA-003
    def test_exit_codes(self):
        self.assertEqual(self.run_script("--env", "staging", str(PASS)).returncode, 0)
        failed = self.run_script("--env", "prod", str(PASS))
        self.assertEqual(failed.returncode, 1)
        self.assertIn("::error::", failed.stdout)
        for bad in ("not json", "{}", "[]"):
            self.assertEqual(self.run_script("--env", "staging", "-", stdin=bad).returncode, 2, bad)


if __name__ == "__main__":
    unittest.main()
