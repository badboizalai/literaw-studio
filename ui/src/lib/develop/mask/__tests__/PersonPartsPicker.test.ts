import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import axe from "axe-core";
import { afterEach, expect, it, vi } from "vitest";
import { initI18n } from "../../../i18n";
import {
  commands,
  events,
  type MaskAiReady,
  type ParsingCapabilityInfo_Serialize,
} from "../../../ipc/bindings";
import AiCapabilityNotice from "../AiCapabilityNotice.svelte";
import PersonPartsPicker from "../PersonPartsPicker.svelte";

vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

afterEach(() => {
  cleanup();
  initI18n("vi");
  vi.restoreAllMocks();
});

const fullCap: ParsingCapabilityInfo_Serialize = {
  capability: "full",
  missing: [],
};

const reducedCap: ParsingCapabilityInfo_Serialize = {
  capability: "reduced",
  missing: ["hair", "clothes", "others"],
  reason: "license_gate",
};

const basicCap: ParsingCapabilityInfo_Serialize = {
  capability: "basic",
  missing: ["body_skin", "neck", "hair", "clothes", "others", "person"],
  reason: "model_absent",
};

const noneCap: ParsingCapabilityInfo_Serialize = {
  capability: "none",
  missing: [
    "face_skin",
    "body_skin",
    "neck",
    "skin_all",
    "hair",
    "clothes",
    "others",
    "person",
    "eye_l",
    "eye_r",
    "iris_l",
    "iris_r",
    "sclera_l",
    "sclera_r",
    "brow_l",
    "brow_r",
    "lip_upper",
    "lip_lower",
    "mouth_inner",
    "teeth",
    "under_eye_l",
    "under_eye_r",
    "nostrils",
  ],
  reason: "model_absent",
};

// TC-INT-PARSE-001 — classes missing in Reduced/Basic/None are disabled with an accessible reason.
it("disables classes unavailable at Reduced and Basic capability tiers with a reason", async () => {
  vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({ status: "ok", data: reducedCap });
  const generate = vi.spyOn(commands, "maskAiGenerate");

  render(PersonPartsPicker, { props: { sessionId: "s1" } });

  const notice = await screen.findByRole("status");
  expect(notice.textContent).toMatch(/tách tóc và quần áo chưa khả dụng/i);

  const hair = screen.getByRole("button", { name: "Mask tóc (AI)" });
  const clothes = screen.getByRole("button", { name: "Quần áo (AI)" });
  const faceSkin = screen.getByRole("button", { name: "Da mặt (AI)" });

  expect(hair.getAttribute("aria-disabled")).toBe("true");
  expect(clothes.getAttribute("aria-disabled")).toBe("true");
  expect(faceSkin.getAttribute("aria-disabled")).not.toBe("true");

  const reasonId = hair.getAttribute("aria-describedby");
  expect(reasonId).toBeTruthy();
  const reasonEl = document.getElementById(reasonId!);
  expect(reasonEl?.textContent).toMatch(/không khả dụng/i);

  // Clicking an unavailable class does not select it or trigger generation.
  await fireEvent.click(hair);
  expect(hair.getAttribute("aria-pressed")).toBe("false");
  expect(generate).not.toHaveBeenCalled();

  cleanup();
  vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({ status: "ok", data: basicCap });
  render(PersonPartsPicker, { props: { sessionId: "s1" } });
  await screen.findByText(/chế độ cơ bản/i);
  expect(screen.getByRole("button", { name: "Da thân (AI)" }).getAttribute("aria-disabled")).toBe("true");
  expect(screen.getByRole("button", { name: "Môi (AI)" }).getAttribute("aria-disabled")).not.toBe("true");

  cleanup();
  vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({ status: "ok", data: noneCap });
  render(PersonPartsPicker, { props: { sessionId: "s1" } });
  await screen.findByText(/không có mô hình phân tách/i);
  expect(screen.getByRole("button", { name: "Da mặt (AI)" }).getAttribute("aria-disabled")).toBe("true");
});

// TC-E2E-PARSE-001 — keyboard selection, Eyes/Lips groups, IPC dispatch, and WCAG AA.
it("groups Eyes and Lips, supports keyboard selection, generates masks, and passes axe AA", async () => {
  vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({ status: "ok", data: fullCap });
  const ready: MaskAiReady = {
    maskId: "m_ai_1",
    paramsVersion: 3,
    classes: ["face_skin", "lip_upper", "lip_lower"],
    missing: [],
    capability: "full",
    lowConfidence: false,
    suggestion: false,
  };
  const generate = vi.spyOn(commands, "maskAiGenerate").mockResolvedValue({ status: "ok", data: ready });
  const ongenerated = vi.fn();

  const { container } = render(PersonPartsPicker, {
    props: {
      sessionId: "s1",
      faceRef: { faceId: "f2", bboxNorm: [0.2, 0.2, 0.3, 0.3] },
      ongenerated,
    },
  });

  await screen.findByText(/đầy đủ/i);

  // Verify Eyes (Mắt) and Lips (Môi) groups exist.
  const eyesGroup = screen.getByRole("group", { name: "Mắt" });
  const lipsGroup = screen.getByRole("group", { name: "Môi" });
  expect(eyesGroup.textContent).toContain("Mắt (AI)");
  expect(eyesGroup.textContent).toContain("Mống mắt (AI)");
  expect(lipsGroup.textContent).toContain("Môi (AI)");
  expect(lipsGroup.textContent).toContain("Răng (AI)");

  const faceSkin = screen.getByRole("button", { name: "Da mặt (AI)" });
  const lips = screen.getByRole("button", { name: "Môi (AI)" });
  expect(faceSkin).toBeInstanceOf(HTMLButtonElement);
  expect(faceSkin.tabIndex).toBe(0);
  faceSkin.focus();
  expect(document.activeElement).toBe(faceSkin);

  await fireEvent.click(faceSkin);
  await fireEvent.click(lips);
  expect(faceSkin.getAttribute("aria-pressed")).toBe("true");
  expect(lips.getAttribute("aria-pressed")).toBe("true");

  await fireEvent.click(screen.getByRole("button", { name: "Tạo mask đã chọn" }));

  await waitFor(() => {
    expect(generate).toHaveBeenCalledWith("s1", "face_parts", {
      classes: ["face_skin", "lip_upper", "lip_lower"],
      faceRef: { faceId: "f2", bboxNorm: [0.2, 0.2, 0.3, 0.3] },
    });
  });
  expect(ongenerated).toHaveBeenCalledWith(ready);

  const { violations } = await axe.run(container, {
    runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] },
    rules: { "color-contrast": { enabled: false } },
  });
  expect(violations.map((violation) => violation.id)).toEqual([]);
});

// TC-E2E-PARSE-001 — async job://done(ai.mask) updates low_confidence notice in vi and en.
it("handles async job://done ai.mask completion and shows low_confidence in vi and en", async () => {
  initI18n("en");
  vi.spyOn(commands, "aiParsingCapability").mockResolvedValue({ status: "ok", data: fullCap });
  let finish: Parameters<typeof events.jobDone.listen>[0] | undefined;
  vi.spyOn(events.jobDone, "listen").mockImplementation(async (handler) => {
    finish = handler;
    return () => {};
  });
  vi.spyOn(commands, "maskAiGenerate").mockImplementation(async () => {
    // Unrelated job is ignored.
    await finish?.({
      event: "job://done",
      id: 0,
      payload: {
        jobId: "j_other",
        summary: {
          kind: "ai.mask",
          sessionId: "s1",
          maskId: "m_other",
          paramsVersion: 1,
          task: "person",
          classes: ["hair"],
          missing: [],
          capability: "full",
          lowConfidence: false,
        },
      },
    });
    await finish?.({
      event: "job://done",
      id: 0,
      payload: {
        jobId: "j_42",
        summary: {
          kind: "ai.mask",
          sessionId: "s1",
          maskId: "m_42",
          paramsVersion: 4,
          task: "person",
          classes: ["hair"],
          missing: [],
          capability: "full",
          lowConfidence: true,
        },
      },
    });
    return { status: "ok", data: { jobId: "j_42" } };
  });

  render(PersonPartsPicker, { props: { sessionId: "s1" } });
  await screen.findByText(/full mode/i);
  const hair = screen.getByRole("button", { name: "Hair mask (AI)" });
  await fireEvent.click(hair);
  await fireEvent.click(screen.getByRole("button", { name: "Create selected mask" }));

  await screen.findByText(/low confidence/i);
  initI18n("vi");
  await screen.findByText(/độ tin cậy thấp/i);
});

// TC-E2E-PARSE-001 — AiCapabilityNotice exposes text status and opens guide anchors.
it("renders AiCapabilityNotice with text status and opens guide anchors", async () => {
  const opened: CustomEvent[] = [];
  const onOpen = (e: Event) => opened.push(e as CustomEvent);
  window.addEventListener("help:open-guide", onOpen);

  render(AiCapabilityNotice, {
    props: { capability: "reduced", lowConfidence: true },
  });

  expect(screen.getByText(/tách tóc và quần áo chưa khả dụng/i)).toBeTruthy();
  expect(screen.getByText(/độ tin cậy thấp/i)).toBeTruthy();

  await fireEvent.click(screen.getByRole("button", { name: "Tìm hiểu cấp năng lực" }));
  await fireEvent.click(screen.getByRole("button", { name: "Cách tinh chỉnh mask" }));

  expect(opened.map((e) => e.detail.anchor)).toEqual([
    "05-mask-chinh-cuc-bo#che-do-co-ban",
    "05-mask-chinh-cuc-bo#khi-mask-chua-chinh-xac",
  ]);
  window.removeEventListener("help:open-guide", onOpen);
});
