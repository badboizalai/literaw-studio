// SPEC-P02 — Phác thảo TS sinh bởi tauri-specta (ui/src/lib/ipc/bindings.ts). KHÔNG sửa tay bản thật. Status: Draft.
// Kiểu DevelopParams phía UI là "sparse" (mọi trường optional) vì core gửi biểu diễn sparse; UI tra default qua ParamMeta.

export type Tier = "oneclick" | "basic" | "advanced";
export type AmountRule = "lerp" | "lerp_mired" | "lerp_points" | "lerp_polar" | "scale" | "discrete"; // REQ-P02-42 (schema cũ "none" đọc như "discrete")
export type ParamKind = "int" | "float" | "bool" | "enum" | "string" | "points" | "array";
export type SourceKind = "raw" | "rgb";
export type GlowMode = "bloom" | "orton";

export type ParamMeta = {
  path: string;            // "/tone/shadows"
  node: string;            // "N08"
  kind: ParamKind;
  default: unknown;
  defaultRgb: unknown | null;
  neutral: unknown;
  min: number | null; max: number | null; step: number | null;
  unit: string | null;     // "K" | "EV" | "%" | "°" | "px"
  options: unknown[] | null;
  i18n: string | null;     // tool-leaf, vd. "edit.basic.shadows" → m[`${i18n}.label`]
  tier: Tier;
  amount: AmountRule;
};

export type CurvePoints = [number, number][];
export type HslBand = { h?: number; s?: number; l?: number };
export type Wheel = { h?: number; s?: number; l?: number };

// Trường snake_case giữ nguyên như sidecar (params không đổi sang camelCase — cùng JSON với .literaw.json).
export type DevelopParams = {
  wb?: { mode?: "as_shot" | "auto" | "custom" | "picker"; temp_k?: number; tint?: number };
  profile?: { id?: string; intensity?: number };
  exposure?: { ev?: number; hl_reconstruct?: "off" | "clip" | "opposed" };
  tone?: { highlights?: number; shadows?: number; whites?: number; blacks?: number; contrast?: number; method?: "auto" | "llf" | "guided" };
  curve?: { rgb?: CurvePoints; r?: CurvePoints; g?: CurvePoints; b?: CurvePoints;
            parametric?: { highlights?: number; lights?: number; darks?: number; shadows?: number; splits?: [number, number, number] };
            lift_blacks?: number };
  presence?: { texture?: number; clarity?: number; dehaze?: number; skin_protect?: boolean };
  hsl?: Partial<Record<"red" | "orange" | "yellow" | "green" | "aqua" | "blue" | "purple" | "magenta", HslBand>>;
  vibrance?: number;
  saturation?: number;
  grading?: { shadows?: Wheel; mids?: Wheel; highlights?: Wheel; global?: Wheel; blending?: number; balance?: number };
  look?: { lut_id?: string | null; amount?: number; skin_protect?: number; skin_protect_scope?: "lut" | "color_stack"; film_sim?: string | null };
  denoise?: { luma?: number; luma_detail?: number; chroma?: number; mode?: "classic" | "ai"; ai_strength?: number };
  sharpen?: { amount?: number; radius?: number; detail?: number; mask?: number };
  lens?: { enable?: boolean; profile_id?: string; distortion?: number; vignette?: number; ca?: boolean };
  geometry?: { crop?: { x?: number; y?: number; w?: number; h?: number; angle?: number; aspect?: string };
               rotate?: 0 | 90 | 180 | 270; flip_h?: boolean;
               perspective?: { v?: number; h?: number; rotate?: number; scale?: number } };
  effects?: { grain?: { amount?: number; size?: number; roughness?: number; seed?: number };
              vignette?: { amount?: number; midpoint?: number; feather?: number; roundness?: number; highlights?: number };
              glow?: { amount?: number; radius?: number; threshold?: number; mode?: GlowMode };
              halation?: { amount?: number; radius?: number } };
  demosaic?: { method?: "auto" | "rcd" | "hq" | "markesteijn1" | "markesteijn3" };
  ai?: { face?: { group_mode?: boolean; max_landmark_faces?: number }; parsing?: { max_parse_faces?: number; capability?: "auto" | "full" | "lite" } };
  masks?: Array<{ id: string; type: string; [k: string]: unknown }>;
  retouch?: { layers?: Array<{ id: string; type: string; [k: string]: unknown }> };
  heal?: { ops?: Array<{ [k: string]: unknown }> }; // schema op: SPEC-M06 (≤ 1000)
};

/** RFC 7396: object lồng; `null` = về default. Kiểu đệ quy Partial cho phép null ở lá. */
export type JsonMergePatch<T> = { [K in keyof T]?: T[K] extends object ? JsonMergePatch<T[K]> | null : T[K] | null };

export type GetParamsResp = { params: DevelopParams; paramsVersion: number; sourceKind: SourceKind };
export type ParamsVersion = { paramsVersion: number };

// commands.devSetParams(sessionId: string, patch: JsonMergePatch<DevelopParams>, label: string | null, coalesceKey: string | null)
//   : Promise<Result<ParamsVersion, IpcError>>
// commands.devGetParams(sessionId: string): Promise<Result<GetParamsResp, IpcError>>
// commands.devResetParams(sessionId: string, scope: "all" | "section", path: string | null): Promise<Result<ParamsVersion, IpcError>>
// commands.devParamCatalog(sourceKind: SourceKind): Promise<Result<ParamMeta[], IpcError>>

export type RenderState = { sessionId: string; state: "idle" | "rendering" | "refining"; quality: "interactive" | "settled"; gen: number; version: number; ms: number };
