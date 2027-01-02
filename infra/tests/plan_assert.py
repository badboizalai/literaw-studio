#!/usr/bin/env python3
"""Assert `terraform show -json` của một env theo SPEC-D05 contracts/resources.md.

Dùng: python3 -I infra/tests/plan_assert.py --env staging plan.json   (`-` = stdin)
Mã thoát: 0 đạt, 1 vi phạm, 2 đầu vào hỏng. Không bao giờ in giá trị attribute nghi là secret.

JSON plan không chứa khối `lifecycle`, nên `prevent_destroy` (REQ-D05-12) phải được kiểm trên HCL.
Cache-Control được kiểm ở ruleset `http_response_headers_transform`.
"""
import argparse
import json
import re
import sys

ENVS = ("dev", "staging", "prod")
HOSTNAMES = {"dl": "dl", "models": "models", "updates": "updates", "api": "api"}
DAY = 86400
IMMUTABLE = "public, max-age=31536000, immutable"
# Không cho destroy/replace ở prod.
PROTECTED = ("cloudflare_r2_bucket", "cloudflare_d1_database", "cloudflare_r2_custom_domain")
SECRET_VALUE = re.compile(
    r"-----BEGIN [A-Z ]*PRIVATE KEY|LRSK1-[A-Za-z0-9]|sntry[su]_[A-Za-z0-9]{16}"
    r"|cf[ua]t_[A-Za-z0-9]{20}|whsec_[A-Za-z0-9]{16}|\bAKIA[0-9A-Z]{16}\b"
)
SECRET_NAME = re.compile(r"secret|passw|token|private_?key|api_?key|access_?key|_sk$", re.IGNORECASE)
SECRET_BINDINGS = ("ACTIVATION_SK", "SUPPORT_TOKEN", "ISSUER_PUBKEYS")


def check(plan, env, destroy_approved=False):
    """Trả về danh sách vi phạm (rỗng = đạt)."""
    errors = []
    variables = {k: v.get("value") for k, v in plan.get("variables", {}).items()}
    domain = variables.get("domain")
    if not domain:
        return ["thiếu variables.domain trong plan"]
    if variables.get("env", env) != env:
        errors.append(f"variables.env khác --env {env}")
    hosts = {k: f"{v}.{domain}" for k, v in {**HOSTNAMES, **(variables.get("hostnames") or {})}.items()}

    changes = [r for r in plan["resource_changes"] if r.get("mode", "managed") == "managed"]
    if env == "prod" and not destroy_approved:
        for r in changes:
            if r["type"] in PROTECTED and "delete" in r["change"]["actions"]:
                errors.append(f"destroy/replace prod bị chặn: {r['address']} "
                              "(cần nhãn PR infra-destroy-approved)")

    resources = {}
    for r in changes:
        after = r["change"].get("after")
        if after is not None:
            resources.setdefault(r["type"], []).append(after)

    _check_r2(errors, resources, env, variables.get("r2_location") or "apac", hosts)
    _check_cdn(errors, resources, hosts)
    _check_workers(errors, resources, env, hosts)
    _check_sentry(errors, resources, plan, env, variables.get("sentry_region") or "eu")
    _check_secrets(errors, plan)
    return errors


def _names(resources, type_, key):
    return {a.get(key): a for a in resources.get(type_, [])}


def _check_r2(errors, resources, env, location, hosts):
    buckets = _names(resources, "cloudflare_r2_bucket", "name")
    wanted = {f"literaw-{k}-{env}" for k in ("releases", "models", "d1-backup")}
    for name in sorted(wanted - set(buckets)):
        errors.append(f"thiếu bucket {name}")
    for name in sorted(set(buckets) - wanted, key=str):
        errors.append(f"bucket ngoài hợp đồng: {name}")
    for name, bucket in buckets.items():
        if str(bucket.get("location")).lower() != location.lower():
            errors.append(f"{name}: location phải là {location}")

    domains = _names(resources, "cloudflare_r2_custom_domain", "domain")
    wanted_domains = {hosts["dl"]: f"literaw-releases-{env}", hosts["models"]: f"literaw-models-{env}"}
    for host, bucket in wanted_domains.items():
        d = domains.get(host)
        if not d or d.get("bucket_name") != bucket or d.get("enabled") is not True:
            errors.append(f"thiếu custom domain {host} bật cho {bucket}")
        elif d.get("min_tls") not in ("1.2", "1.3"):
            errors.append(f"{host}: min_tls phải >= 1.2")
    for host in sorted(set(domains) - set(wanted_domains), key=str):
        errors.append(f"custom domain ngoài hợp đồng: {host}")

    for managed in resources.get("cloudflare_r2_managed_domain", []):
        if managed.get("enabled") is not False:
            errors.append(f"{managed.get('bucket_name')}: không được bật public r2.dev")

    expire = {}  # bucket -> [(prefix, max_age giây)]
    for lifecycle in resources.get("cloudflare_r2_bucket_lifecycle", []):
        for rule in lifecycle.get("rules") or []:
            delete = rule.get("delete_objects_transition")
            if delete and rule.get("enabled"):
                prefix = (rule.get("conditions") or {}).get("prefix") or ""
                age = (delete.get("condition") or {}).get("max_age")
                expire.setdefault(lifecycle.get("bucket_name"), []).append((prefix, age))
    releases = f"literaw-releases-{env}"
    for prefix in ("nightly/", "beta/"):
        if (prefix, 30 * DAY) not in expire.get(releases, []):
            errors.append(f"{releases}: lifecycle phải xóa {prefix} sau 30 ngày")
    for prefix, _ in expire.get(releases, []):
        if "stable/".startswith(prefix) or prefix.startswith("stable/"):
            errors.append(f"{releases}: lifecycle không được xóa stable/")
    backup = f"literaw-d1-backup-{env}"
    if expire.get(backup) != [("", 90 * DAY)]:
        errors.append(f"{backup}: lifecycle phải xóa mọi object sau 90 ngày")
    if expire.get(f"literaw-models-{env}"):
        errors.append(f"literaw-models-{env}: không được có lifecycle xóa")


def _rules(resources, phase):
    return [rule
            for ruleset in resources.get("cloudflare_ruleset", []) if ruleset.get("phase") == phase
            for rule in ruleset.get("rules") or [] if rule.get("enabled") is not False]


def _check_cdn(errors, resources, hosts):
    cache = []  # (expression, giá trị Cache-Control)
    for rule in _rules(resources, "http_response_headers_transform"):
        headers = (rule.get("action_parameters") or {}).get("headers") or {}
        value = (headers.get("Cache-Control") or {}).get("value")
        if value:
            cache.append((rule.get("expression", ""), value))
    # shortcut: so khớp chuỗi con, không phân tích biểu thức; đủ vì module do ta viết.
    versioned = (("dl", "/stable/v"), ("dl", "/beta/v"), ("models", "/models/"))
    for host, path, value in (*((h, p, IMMUTABLE) for h, p in versioned),
                              ("models", "/models.lock.json", "public, max-age=300")):
        if not any(f'"{hosts[host]}"' in expr and path in expr and v == value for expr, v in cache):
            errors.append(f"thiếu cache rule {hosts[host]} {path} -> {value}")
    for expr, value in cache:
        if "immutable" in value and not any(path in expr for _, path in versioned):
            errors.append("cache rule immutable ngoài đường dẫn có phiên bản")

    if not any(
        rule.get("action") == "block"
        and f'"{hosts["api"]}"' in rule.get("expression", "") and '"/v1/"' in rule.get("expression", "")
        and (limit := rule.get("ratelimit") or {}).get("requests_per_period") == 60
        and limit.get("period") == 60 and limit.get("mitigation_timeout") == 60
        and "ip.src" in (limit.get("characteristics") or [])
        for rule in _rules(resources, "http_ratelimit")
    ):
        errors.append(f"thiếu rate limit {hosts['api']}/v1/ 60 req/phút/IP, block 60 s")

    policies = resources.get("cloudflare_notification_policy", [])
    for kind in ("worker-5xx", "billing"):
        if not any(kind in str(p.get("name")) and p.get("enabled") is True
                   and any((p.get("mechanisms") or {}).values()) for p in policies):
            errors.append(f"thiếu notification {kind} đang bật và có nơi nhận")


def _check_workers(errors, resources, env, hosts):
    scripts = _names(resources, "cloudflare_workers_script", "script_name")
    update, license_ = f"literaw-update-{env}", f"literaw-license-{env}"
    wanted_bindings = {
        update: {("RELEASES", "r2_bucket", f"literaw-releases-{env}"), ("CONFIG", "kv_namespace", None)},
        license_: {("DB", "d1", None), ("CONFIG", "kv_namespace", None),
                   ("BACKUP", "r2_bucket", f"literaw-d1-backup-{env}")},
    }
    for name, wanted in wanted_bindings.items():
        script = scripts.get(name)
        if script is None:
            errors.append(f"thiếu Worker {name}")
            continue
        have = {(b.get("name"), b.get("type"), b.get("bucket_name") if b.get("type") == "r2_bucket" else None)
                for b in script.get("bindings") or []}
        for binding in sorted(wanted - have, key=str):
            errors.append(f"{name}: thiếu hoặc sai binding {binding[0]} ({binding[1]})")
        if env != "dev":
            observability = script.get("observability") or {}
            logs_on = script.get("logpush") or script.get("tail_consumers")
            if name == license_:
                logs_on = (logs_on or observability.get("enabled")
                           or (observability.get("logs") or {}).get("enabled"))
            if logs_on:
                errors.append(f"{name}: logs phải tắt ở {env}")

    for script in resources.get("cloudflare_workers_script", []):
        for b in script.get("bindings") or []:
            name = str(b.get("name"))
            if (str(b.get("type")).startswith("secret") or name in SECRET_BINDINGS
                    or (b.get("type") in ("plain_text", "json") and SECRET_NAME.search(name))):
                errors.append(f"binding secret {name} không được khai trong Terraform "
                              "(dùng wrangler secret put)")

    routes = {(r.get("pattern"), r.get("script")) for r in resources.get("cloudflare_workers_route", [])}
    for pattern, script in ((f"{hosts['updates']}/*", update), (f"{hosts['api']}/*", license_)):
        if (pattern, script) not in routes:
            errors.append(f"thiếu route {pattern} -> {script}")

    crons = [(t.get("script_name"), s.get("cron"))
             for t in resources.get("cloudflare_workers_cron_trigger", [])
             for s in t.get("schedules") or []]
    if crons != [(license_, "0 19 * * SUN")]:
        errors.append(f"cron phải đúng một: {license_} '0 19 * * SUN'")

    if f"literaw-licenses-{env}" not in _names(resources, "cloudflare_d1_database", "name"):
        errors.append(f"thiếu D1 literaw-licenses-{env}")
    if f"literaw-config-{env}" not in _names(resources, "cloudflare_workers_kv_namespace", "title"):
        errors.append(f"thiếu KV literaw-config-{env}")


def _check_sentry(errors, resources, plan, env, region):
    project = _names(resources, "sentry_project", "name").get(f"literaw-desktop-{env}")
    if not project or project.get("platform") != "native":
        errors.append(f"thiếu sentry_project literaw-desktop-{env} platform native")
    if "desktop-dsn" not in _names(resources, "sentry_key", "name"):
        errors.append("thiếu sentry_key desktop-dsn")
    alerts = sum(len(resources.get(t, [])) for t in ("sentry_issue_alert", "sentry_metric_alert"))
    if alerts != 2:
        errors.append(f"cần đúng 2 alert Sentry, có {alerts}")
    if not plan.get("planned_values", {}).get("outputs", {}).get("sentry_dsn", {}).get("sensitive"):
        errors.append("output sentry_dsn phải có và sensitive = true")
    if region not in ("eu", "us"):
        errors.append("sentry_region phải là eu hoặc us")


def _check_secrets(errors, plan):
    # `variables` là input đã khai (gồm token plan); JSON plan vì thế không được công bố.
    for section, value in plan.items():
        if section == "variables":
            continue
        for path, text in _strings(value, section):
            if SECRET_VALUE.search(text):
                errors.append(f"giá trị giống secret tại {path}")

    for r in plan["resource_changes"]:
        change = r["change"]
        for side in ("before", "after"):
            _named(errors, change.get(side), change.get(f"{side}_sensitive"), f"{r['address']}.{side}")
    for path, _ in _strings(plan.get("configuration", {}), "configuration"):
        parts = path.split(".")
        if parts[-1] == "constant_value" and SECRET_NAME.search(parts[-2]):
            errors.append(f"secret viết cứng tại {path}")


def _strings(node, path):
    if isinstance(node, str):
        yield path, node
    elif isinstance(node, (dict, list)):
        for key, child in node.items() if isinstance(node, dict) else enumerate(node):
            yield from _strings(child, f"{path}.{key}")


def _named(errors, node, mask, path):
    """Attribute tên giống secret, có giá trị chuỗi và không được provider đánh dấu sensitive."""
    if mask is True or not isinstance(node, (dict, list)):
        return
    for key, child in node.items() if isinstance(node, dict) else enumerate(node):
        if isinstance(node, dict):
            child_mask = mask.get(key) if isinstance(mask, dict) else None
        else:
            child_mask = mask[key] if isinstance(mask, list) and key < len(mask) else None
        if child and isinstance(child, str) and child_mask is not True and SECRET_NAME.search(str(key)):
            errors.append(f"attribute giống secret: {path}.{key}")
        _named(errors, child, child_mask, f"{path}.{key}")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("plan", help="JSON của `terraform show -json`, `-` là stdin")
    parser.add_argument("--env", required=True, choices=ENVS)
    parser.add_argument("--destroy-approved", action="store_true",
                        help="PR có nhãn infra-destroy-approved")
    args = parser.parse_args(argv)
    try:
        if args.plan == "-":
            plan = json.load(sys.stdin)
        else:
            with open(args.plan, encoding="utf-8") as f:
                plan = json.load(f)
        # Plan rỗng hoặc sai định dạng không được coi là đạt.
        if not isinstance(plan["resource_changes"], list):
            raise TypeError("resource_changes")
        errors = check(plan, args.env, args.destroy_approved)
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as e:
        print(f"::error::không đọc được plan JSON ({type(e).__name__})")
        return 2
    for error in errors:
        print(f"::error::{error}")
    print(f"plan_assert {args.env}: {len(errors)} vi phạm")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
