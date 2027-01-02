# 05 — API Contracts (Tauri commands UI ↔ Core)

- **Mục đích:** Hợp đồng giao tiếp giữa UI (Svelte) và core Rust: command, tham số, kết quả, lỗi, sự kiện.
- **Phạm vi:** `literaw-app::commands`; wrapper TS sinh tự động vào `ui/src/lib/ipc/`.
- **Chủ sở hữu:** Tech Lead + Frontend
- **Trạng thái:** Draft (v0.2 — áp CHG-008/CHG-009, 2026-12-17; đổi có kiểm soát qua PR + cập nhật tài liệu này)
- **Liên kết:** [01_ARCHITECTURE_OVERVIEW](../04-architecture/01_ARCHITECTURE_OVERVIEW.md) §6–7, [06_DATA_MODEL_FORMATS](../04-architecture/06_DATA_MODEL_FORMATS.md)

## 1. Quy ước chung
- Tên command `snake_case`, nhóm theo tiền tố (`app_`, `lib_`, `dev_`, `mask_`, `ret_`, `preset_`, `ai_`, `exp_`, `guide_`, `lic_`, `upd_`, `priv_`, `batch_`, `face_`, `settings_`, `gpu_`, `cache_`, `paths_`). Tên JS = `camelCase` trong wrapper.
- Tham số/kết quả: JSON (serde, `camelCase`). Pixel **không** đi qua JSON (xem §10).
- **Lỗi:** mọi command trả `Result<T, IpcError>`:
```ts
interface IpcError { code: ErrorCode; messageKey: string; params?: Record<string, string|number>;
                     severity: 'info'|'warning'|'error'|'fatal'; recoverable: boolean; detail?: string /* chỉ log, không hiển thị */ }
```
- Định danh: `imageId: string` = `"i" + blake3(đường dẫn chuẩn hoá)` (DEC-044; đổi tên/di chuyển file = ảnh mới), `sessionId: string` (ảnh đang mở), `jobId: string`, `maskId`, `layerId`.
- **Mutation** trả `{ paramsVersion: number }`; UI bỏ qua event cũ có `version` nhỏ hơn.
- Command nặng trả ngay `jobId` + sự kiện tiến độ (`job://progress|done|failed|cancelled`).
- Phiên bản API: `app_get_info().apiVersion` (semver); UI kiểm tương thích khi khởi động.

## 2. Danh mục mã lỗi (`ErrorCode`)
> `messageKey` = `common.error.` + snake(code bỏ tiền tố `E_`) (DEC-011, DEC-154; nguồn: SPEC-F04 `contracts/error-codes.json`).

| Code | messageKey | Ý nghĩa | recoverable |
|---|---|---|---|
| `E_UNKNOWN` | `common.error.unknown` | Lỗi nội bộ | – |
| `E_CANCELLED` | `common.error.cancelled` | Bị hủy | ✔ |
| `E_INVALID_ARG` | `common.error.invalid_arg` | Tham số sai/ngoài range | ✔ |
| `E_NOT_FOUND` | `common.error.not_found` | File/mask/session không tồn tại | ✔ |
| `E_PERMISSION` | `common.error.permission` | Không có quyền truy cập đường dẫn | ✔ |
| `E_DECODE_UNSUPPORTED_CAMERA` | `common.error.decode_unsupported_camera` | Máy ảnh chưa hỗ trợ | ✔ |
| `E_DECODE_CORRUPT` | `common.error.decode_corrupt` | File hỏng | ✔ |
| `E_GPU_UNAVAILABLE` | `common.error.gpu_unavailable` | Không có GPU/DX12 → CPU mode | ✔ |
| `E_GPU_DEVICE_LOST` | `common.error.gpu_device_lost` | Mất thiết bị, đang khôi phục | ✔ |
| `E_OOM` | `common.error.oom` | Hết RAM/VRAM | ✔ |
| `E_MODEL_REQUIRED` | `common.error.model_required` | Cần tải model | ✔ |
| `E_MODEL_INTEGRITY` | `common.error.model_integrity` | sha256 sai | ✔ |
| `E_MODEL_DOWNLOAD` | `common.error.model_download` | Mạng/CDN lỗi | ✔ |
| `E_AI_FAILED` | `common.error.ai_failed` | Suy luận lỗi | ✔ |
| `E_NO_FACE` | `common.error.ai_no_face` | Không tìm thấy khuôn mặt | ✔ |
| `E_SIDECAR_NEWER` | `common.error.sidecar_newer` | Sidecar từ bản mới hơn (chỉ đọc) | ✔ |
| `E_SIDECAR_CORRUPT` | `common.error.sidecar_corrupt` | Sidecar hỏng (đã khôi phục .bak?) | ✔ |
| `E_PRESET_INVALID` | `common.error.preset_invalid` | Preset/xmp/cube không hợp lệ | ✔ |
| `E_EXPORT_DISK` | `common.error.export_disk` | Ổ đĩa đầy/ghi lỗi | ✔ |
| `E_LICENSE_INVALID` | `common.error.license_invalid` | License sai/hỏng | ✔ |
| `E_LICENSE_EXPIRED` | `common.error.license_expired` | Hết hạn trial/không áp dụng | ✔ |
| `E_UPDATE_SIGNATURE` | `common.error.update_signature` | Chữ ký cập nhật sai | – |
| `E_NETWORK_OFF` | `common.error.network_off` | Chế độ offline/không có mạng | ✔ |
| `E_API_VERSION` | `common.error.api_version` | UI/core lệch `apiVersion` major — lỗi chặn khi khởi động (SPEC-F04 REQ-F04-13; Q-F04-03) | – |
| `E_CONSENT_REQUIRED` | `common.error.consent_required` | Chưa đồng ý xử lý dữ liệu nhóm người cho thư mục (CHG-008) | ✔ |
| `E_INVALID_STATE` | `common.error.invalid_state` | Thao tác không hợp lệ với trạng thái job hiện tại (CHG-008) | ✔ |
| `E_TIMEOUT` | `common.error.timeout` | Quá thời hạn (vd. `gpu_select`; CHG-009) | ✔ |

## 3. App & Settings
| Command | Params | Return | Lỗi | Ghi chú |
|---|---|---|---|---|
| `app_ping` | – | `"pong"` | – | round-trip p95 ≤ 1 ms (SPEC-F04; Q-F04-03) |
| `app_get_state` | – | `{openSessions:{sessionId, imageId, paramsVersion}[], runningJobs:JobBrief[], safeMode}` (`pendingOpen`, `portable`: thêm ở SPEC-D01) | – | UI resync sau reload webview (F04 REQ-F04-15; F06) |
| `job_cancel` | `{jobId}` | `{}` | `E_NOT_FOUND`, `E_INVALID_STATE` | chung cho mọi job; dừng ≤ 200 ms, phát `job://cancelled` (F04 REQ-F04-11) |
| `app_log_frontend` | `{level, message, stack?}` | `void` | – | ≤ 20 bản ghi/phút, ≤ 4 KB/bản (F06 REQ-F06-15) |
| `dev_debug_*` | tuỳ lệnh | – | – | **chỉ build test/dev** (`cfg(any(test, feature="debug-commands"))`), không có trong release (Q-F04-03) |
| `app_get_info` | – | `{version, apiVersion, build, os, gpu:{name, vendor, backend, vramMb, f16}, aiProviders:string[], cpuCores, ramMb}` | – | gọi đầu tiên lúc khởi động; `gpu` = `null` khi host chưa có adapter; lệch `apiVersion` (major; pre-1.0 cả minor) → `E_API_VERSION` |
| `app://open-paths` (event) | – | `{paths: string[]}` (đường dẫn tồn tại từ argv/instance thứ hai; ≤ 16 KB/event, chia lô) | – | chỉ phát sau khi UI `emit('app://open-paths-ready')`; UI mở bằng `lib_open_path` (SPEC-U01 REQ-U01-15) |
| `app_get_memory` | – | `{workingSetMb, webviewMb?}` (MB; `workingSetMb` = tiến trình host, `webviewMb` = tổng tiến trình con) | `E_UNKNOWN` | thanh trạng thái poll ≤ 1 Hz, chỉ khi cửa sổ hiển thị (SPEC-U01 REQ-U01-18/26) |
| `settings_get` | – | `Settings` (06 §7, schema v2) | – | báo cáo nạp/migrate qua `settings_load_report` (giữ chữ ký `Settings`, CHG-009 phương án đề xuất) |
| `settings_set` | `{patch: Partial<Settings>}` | `Settings` | `E_INVALID_ARG` (kèm `pointer` JSON Pointer) | phát `settings://changed {paths[]}` (JSON Pointer) |
| `settings_load_report` | – | `LoadReport{migrated_from, reset_fields, corrupt_backup}` | – | chỉ có nghĩa lần đầu sau khởi động |
| `settings_reset` | `{section}` | `Settings` | `E_INVALID_ARG` | |
| `gpu_list_adapters` | – | `GpuAdapter[]` | – | |
| `gpu_select` | `{adapterId, backend}` | `{jobId}` (`kind:'gpu.switch'`) | `E_GPU_UNAVAILABLE`, `E_TIMEOUT` | phát `dev://degraded{reason:'gpu_switch'}` khi đang chuyển |
| `cache_stats` | – | `CacheStat[]` | – | |
| `paths_move` | `{dir, dest, mode}` | `{jobId}` (`kind:'paths.move'`) | `E_PERMISSION`, `E_EXPORT_DISK` | |
| `locale_list` | – | `{id, name, dir}[]` | – | từ `_meta.json` |
| `app_open_external` | `{url}` | `void` | `E_INVALID_ARG` | allowlist miền |
| `app_reveal_in_explorer` | `{path}` | `void` | `E_PERMISSION` | |
| `app_get_diagnostics` | – | `{logPath, report: string}` | – | copy khi báo lỗi (đã scrub) |
| `app_clear_cache` | `{kind:'thumbs'\|'ai'\|'temp'\|'all'}` | `{jobId}` (`kind:'cache.clear'`, `summary{freedBytes}`) | | bất đồng bộ (CHG-009); không đụng `queue.json`/`faces.db` (06 §6.2) |

## 4. Library
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `lib_pick_folder` | – | `{folderId, path}\|null` | `E_PERMISSION` (thêm vào FS scope) |
| `lib_list_folders` | – | `FolderNode[]` | |
| `lib_scan_folder` | `{folderId, recursive}` | `{jobId}` | `E_NOT_FOUND` |
| `lib_list_images` | `{folderId, filter?:{rating?,flag?,label?,text?,hasEdit?}, sort:{by,dir}, offset, limit}` | `{items: ImageSummary[], total}` | |
| `lib_get_thumbnail` | `{imageId, size:256\|1024}` | URL `literaw://thumb/{imageId}/{size}?v=…` (ảnh qua custom protocol) | `E_DECODE_*` |
| `lib_get_metadata` | `{imageId}` | `{exif, camera, lens, dims, iso, shutter, aperture, focal, time, gps?}` | |
| `lib_set_rating` | `{imageIds[], rating:0..5}` | `{updated}` | |
| `lib_set_flag` | `{imageIds[], flag:'pick'\|'reject'\|null}` | `{updated}` | |
| `lib_set_label` | `{imageIds[], color}` | | |
| `lib_set_keywords` | `{imageIds[], add[], remove[]}` | | |
| `lib_delete_images` | `{imageIds[], toTrash:true}` | `{deleted}` | `E_PERMISSION` |
Events: `lib://scan-progress {jobId, scanned, total}`, `lib://changed {folderId}` (FS watcher), `lib://thumb-ready {imageId, size}`.
`ImageSummary = {imageId, filename, w,h, rating, flag, label, hasSidecar, captureTime, camera, isRaw}`.

## 5. Develop (phiên chỉnh ảnh)
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `dev_open_image` | `{imageId}` | `{sessionId, params: ParamTree, masks:Mask[], retouch, history:{head,count}, meta, previewInit:{embeddedJpegUrl}}` | `E_DECODE_*`, `E_OOM` |
| `dev_close_image` | `{sessionId}` | `void` (autosave) | |
| `dev_get_params` | `{sessionId}` | `{params, paramsVersion}` | |
| `dev_set_params` | `{sessionId, patch: JsonMergePatch, label?: string, coalesceKey?: string}` | `{paramsVersion}` | `E_INVALID_ARG` (path/range) |
| `dev_reset_params` | `{sessionId, scope:'all'\|'section', path?}` | `{paramsVersion}` | |
| `dev_undo` / `dev_redo` | `{sessionId}` | `{paramsVersion, labelKey}` | |
| `dev_history_list` | `{sessionId}` | `{entries:{i,labelKey,t}[], head}` | |
| `dev_history_goto` | `{sessionId, index}` | `{paramsVersion}` | |
| `dev_snapshot_create` | `{sessionId, name}` | `{snapshotId}` | |
| `dev_snapshot_list` / `dev_snapshot_restore` / `dev_snapshot_delete` | | | |
| `dev_auto_tone` | `{sessionId}` | `{patch}` (không áp, UI xác nhận) | |
| `dev_auto_wb` | `{sessionId, mode:'auto'\|'skin'\|'neutral'}` | `{patch}` | |
| `dev_pick_wb` | `{sessionId, x, y}` (toạ độ chuẩn hóa) | `{tempK, tint}` | |
| `dev_get_pixel_info` | `{sessionId, x, y}` | `{r,g,b,l,a,b}` (hiển thị) | |
| `dev_set_viewport` | `{sessionId, x,y,w,h, zoom, canvasPx:{w,h}, quality:'interactive'\|'settled'}` | `void` | |
| `dev_compare_set` | `{sessionId, mode:'off'\|'before'\|'split', splitAt?}` | `void` | |
| `dev_get_histogram` | `{sessionId}` | stream qua Channel | |
| `dev_copy_params` | `{sessionId, groups:string[]}` → `{clipboardId}` / `dev_paste_params {sessionIds[], clipboardId}` | | |
| `dev_crop_set` | `{sessionId, crop}` | `{paramsVersion}` | |
| `dev_save_sidecar` | `{sessionId}` | `{path}` | `E_SIDECAR_*` |
Events: `dev://preview-frame {sessionId, gen, slot, w, h, version, level, final:boolean}` (kèm SharedBuffer/protocol URL), `dev://render-state {sessionId, state:'loading'\|'idle'\|'rendering'\|'refining', ms}`, `dev://open-failed {sessionId, error: IpcError}` (decode nền lỗi; không phát khi hủy), `dev://histogram {sessionId}` (Channel binary), `dev://params-changed {sessionId, paramsVersion, source:'ui'\|'undo'\|'preset'\|'auto'}`, `dev://degraded {sessionId, reason:'gpu_lost'\|'cpu_fallback'\|'low_memory'\|'gpu_switch'}`.

## 6. Mask & Local adjustments
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `mask_create` | `{sessionId, type:'brush'\|'linear'\|'radial'\|'luminance'\|'color'\|'ai', init:{…}}` | `{maskId, paramsVersion}` | `E_MODEL_REQUIRED` (ai) |
| `mask_update` | `{sessionId, maskId, patch}` | `{paramsVersion}` | |
| `mask_delete` / `mask_duplicate` / `mask_reorder` | | | |
| `mask_brush_stroke` | `{sessionId, maskId, stroke:{pts[],r,feather,flow,erase}}` (dirty-rect) | `{paramsVersion}` | |
| `mask_ai_generate` | `{sessionId, task:'subject'\|'sky'\|'person'\|'face_parts', options}` | `{jobId}` → event `ai://mask-ready {maskId}` | `E_MODEL_REQUIRED`, `E_NO_FACE`, `E_AI_FAILED` |
| `mask_get_overlay` | `{sessionId, maskId}` | URL `literaw://mask/{sessionId}/{maskId}?v=…` | |
| `mask_set_adjust` | `{sessionId, maskId, adjust}` | `{paramsVersion}` | |

## 7. Retouch
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `ret_analyze_faces` | `{sessionId}` | `{faces:[{faceId, bbox, landmarksCount, confidence, parts:{skin,eyes,lips,hair,teeth}}]}` (cache) | `E_MODEL_REQUIRED`, `E_NO_FACE` |
| `ret_apply_auto` | `{sessionId, level:'light'\|'natural'\|'studio', faceIds?, contextId?, skinTone?:'keep'\|'cool'\|'warm'\|'cream'\|'honey'}` | `{layerIds[], paramsVersion, metrics, skipped, featureNotices, toneNotices?}` | `E_NOT_FOUND`, `E_INVALID_STATE`, `E_NO_FACE`, `E_MODEL_REQUIRED`, `E_INVALID_ARG` |
| `ret_layer_upsert` | `{sessionId, layer:{id?,type,params,faceRef?,ai?,maskRef?,opacity?,enabled?}}` | `{layerId, paramsVersion, metrics, scaleFallback, featureNotices, liquifyNotices, toneNotices?}` | `E_INVALID_ARG`, `E_NOT_FOUND`, `E_INVALID_STATE`, `E_NO_FACE`, `E_MODEL_REQUIRED` |
| `ret_layer_delete` / `ret_layer_reorder` | | | |
| `ret_blemish_detect` | `{sessionId, sensitivity:0..100, keepMoles:boolean}` | `{proposals:[{id,x,y,r,kind,score}]}` | `E_MODEL_REQUIRED` |
| `ret_blemish_apply` | `{sessionId, proposalIds[]\|'all', engine:'patch'\|'lama'}` | `{paramsVersion}` | |
| `ret_heal_spot` | `{sessionId, spot:{x,y,r,src?:{x,y}, mode:'heal'\|'clone'}}` | `{layerId, paramsVersion}` | |
| `ret_liquify_set` | `{sessionId, faceId, sliders:{faceSlim?,chin?,eyeEnlarge?,noseWing?,…}}` | `{paramsVersion, displacementPct:{jaw,eye,nose,chin}, limited:boolean}` | |
| `ret_liquify_brush` | `{sessionId, op:'push'\|'pinch'\|'bloat'\|'twirl'\|'reconstruct', stroke}` | `{paramsVersion}` | |
| `ret_get_metrics` | `{sessionId}` | `{trs, faces, features, liquify, imageLineBendMaxPx, imageLineBendCount, liquifyNotices}` (`SkinMetrics`: `meanDlab`, `faceNeckDe`, `tonePreset`, `toneAmount`…) | `E_NOT_FOUND` |
| `ret_body_set` | `{sessionId, sliders:{waist?,legsLong?,…}}` (v1.1) | `{paramsVersion}` | |
Events: `ret://metrics {sessionId, …}`, `ai://progress {jobId, phase, pct}`.

## 8. Preset, LUT, Look
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `preset_list` | `{category?, tag?, text?, source:'system'\|'user'\|'all'}` | `PresetSummary[]` (id, tên theo locale, thumb URL, tags) | |
| `preset_preview` | `{sessionId, presetId, amount}` | `{previewUrl}` (thumbnail render nhanh) | |
| `preset_apply` | `{sessionId\|sessionIds[], presetId, amount:0..200, includes?}` | `{paramsVersion}` | `E_PRESET_INVALID` |
| `preset_save` | `{sessionId, name:{vi,en?}, includes, category, tags}` | `{presetId}` | |
| `preset_delete` / `preset_rename` / `preset_favorite` | | | |
| `preset_import_xmp` | `{path}` | `{presetId, report:{mapped[], approximated[], unsupported[], processVersion}}` | `E_PRESET_INVALID` |
| `preset_import_pack` | `{path}` | `{imported, skipped, errors[]}` | |
| `preset_export` | `{presetId, format:'json'\|'xmp'\|'pack', path}` | `{path}` | |
| `look_import_lut` | `{path, inputSpace?}` (mặc định `display_srgb`; tên lấy từ `file_stem`) | `LutRecord` | `E_INVALID_ARG` (`params.path = "lut" \| "hald"`, `reason`, `line?`), `E_NOT_FOUND` |
| `look_import_lut_bytes` | `{bytes: number[], name, inputSpace?}` (nhị phân thô, không base64 — `REQ-F04-12`) | `LutRecord` | `E_INVALID_ARG` (`params.path = "lut" \| "hald"`, `reason`, `line?`) |
| `look_list` | – | `LutRecord[]` | `E_UNKNOWN` |
| `look_remove` | `{id}` | `{}` | `E_NOT_FOUND` |
| `look_export_cube` | `{id, path}` (chỉ ghi đuôi `.cube`) | `{}` | `E_INVALID_ARG` (`params.path = "lut"`, `reason: "extension"`), `E_NOT_FOUND` |
| `profile_list` | `{cameraMake?, cameraModel?}` | `{id, name, kind}[]` | |

> Ghi chú `look_*` (`SPEC-P08`, `T-P08-12`, `CHG-0069`): thay thế `preset_import_lut`/`lut_list`; không dùng `#[specta::specta]` (đăng ký qua `collect_commands!` theo `DEC-162`/`CHG-010`). Trong mã hiện tại, nhánh đọc Hald CLUT chưa nối vào `look_import_lut` (chờ `T-P08-11`), nhưng hàm ánh xạ lỗi đã chuẩn bị `params.path = "hald"`. `LutRecord`: `{id, name, kind, size3d?, size1d?, inputSpace, sourceFormat, builtin, importedAt?, licenseNote?}`.

## 9. AI models
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `ai_models_list` | – | `{id,task,version,sizeBytes,state:'absent'\|'downloading'\|'ready'\|'update',license, precision}[]` | |
| `ai_model_ensure` | `{modelId}` | `{state}` ; nếu absent → event `ai://model-required` | |
| `ai_model_download` | `{modelId}` | `{jobId}` | `E_MODEL_DOWNLOAD`, `E_NETWORK_OFF`, `E_MODEL_INTEGRITY` |
| `ai_model_cancel` / `ai_model_delete` | | | |
| `ai_model_import_offline` | `{path}` | `{modelId}` | `E_MODEL_INTEGRITY` |
| `ai_get_runtime` | | `{provider:'directml'\|'cpu', adapter, vramBudgetMb, loaded:string[]}` | |
Events: `ai://model-required {modelId, sizeBytes, license}`, `ai://download-progress {jobId, modelId, done, total, bps}`, `ai://model-ready {modelId}`.

## 10. Export & Batch
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `exp_start` | `{imageIds[]\|sessionIds[], settings:{format,quality,subsampling,colorSpace,bitDepth,resize,sharpenFor,metadata,watermark,destination,filenameTemplate,overwrite:'skip'\|'rename'\|'ask'}, paramsSnapshot?: Record<ImageId, ParamsJson>}` (hàng đợi U08 truyền bản chụp nội bộ trong core, không đi qua WebView — CHG-0065) | `{jobId, total}` | `E_EXPORT_DISK`, `E_PERMISSION`, `E_INVALID_ARG` (snapshot thiếu khóa ảnh) |
| `exp_cancel` | `{jobId}` | `void` | |
| `exp_queue_list` | | `JobQueueState` (vị trí, ưu tiên, bản chụp; `state` ∈ `queued\|running\|paused\|done\|failed\|cancelled`) | |
| `exp_pause` / `exp_resume` | `{jobId}` | `void` | `E_NOT_FOUND`, `E_INVALID_STATE` |
| `exp_queue_reorder` | `{jobId, position}` (`position` đếm từ 0) | `JobQueueState` | `E_INVALID_STATE` (chỉ job `queued`) |
| `exp_queue_retry_failed` | `{jobId}` | `{jobId}` (job mới, chỉ ảnh lỗi) | |
| `exp_queue_discard` | `{jobId}` | `void` | bỏ job chưa xong sau crash |
| `exp_estimate` | `{imageIds[], settings}` | `{bytes, seconds}` | |
| `batch_copy` | `{imageId, groups[]}` (xem `SPEC-U08/contracts/ipc-batch.md` §1) | `CopyResult` | `E_INVALID_ARG`, `E_NOT_FOUND` |
| `batch_paste` / `batch_sync` / `batch_match` | `PasteRequest` / `SyncRequest` / `MatchRequest` (tối đa 1 500 ảnh đích) | `BatchStarted` | `E_INVALID_ARG`, `E_NOT_FOUND` |
| `batch_undo` | `{batchId}` | `BatchStarted` (ảnh đã chỉnh tiếp ⇒ bỏ qua `edited_after_batch`) | `E_NOT_FOUND` |
| `batch_auto_sync_set` / `batch_auto_sync_get` | `{enabled, primary?, targets[]?, groups[]?}` / – | `AutoSyncState` | `E_INVALID_ARG` |
| `face_consent_get` / `face_consent_set` *(hoãn v1.x, không đăng ký ở v1 — CHG-0065)* | `{folderId}` / `{folderId, granted}` | `{granted, at?}` / `void` | (nhóm người, sau cờ `batch-face-group` + model `face_embed` ready) |
| `face_group_run` *(hoãn v1.x — CHG-0065)* | `{folderId, imageIds?[]}` | `{jobId}` (`kind:'batch.face_group'`) | `E_MODEL_REQUIRED`, `E_CONSENT_REQUIRED` |
| `face_group_list` / `face_group_edit` *(hoãn v1.x — CHG-0065)* | `{folderId}` / `{folderId, edit}` | `FaceGroupingResult` | `E_NOT_FOUND` |
| `face_crop_get` *(hoãn v1.x — CHG-0065)* | `{groupId}` | Channel nhị phân (§13), WebP 96 px | |
| `face_data_delete` *(hoãn v1.x — CHG-0065)* | `{folderId?}` | `{deleted}` | ≤ 2 s |
Events: `job://progress {jobId, kind:'export.single'\|'export.batch'\|'batch.sync'\|'batch.match'\|'batch.autosync'\|'batch.face_group'\|'scan'\|'ai'\|'gpu.switch'\|'cache.scan'\|'cache.clear'\|'paths.move', done, total, etaS, current?}` (≤ 10/s), `job://done {jobId, summary}`, `job://failed {jobId, error:IpcError, imageId?}`, `job://cancelled {jobId}`, `job://paused {jobId, reason:'user'\|'disk'\|'permission'\|'conflict'}`, `job://queue-changed {JobQueueState}` (`errors` rỗng để giữ event ≤ 16 KB; UI lấy lỗi qua `exp_queue_list` — CHG-0065).

## 11. Guide, Tooltip & Onboarding
> **Bỏ khỏi API (DEC-104, CHG-0066):** `guide_index`, `guide_get_page`, `guide_search`, `tooltip_get` không dùng (sổ hướng dẫn biên dịch lúc build thành tài sản tĩnh trong UI, tooltip đọc thẳng `locales/*.json`). Năm command dưới đây thuộc SPEC-U07 (`SPEC-U07/contracts/ipc-onboarding.md`, CHG-0067).

| Command | Params | Return | Lỗi |
|---|---|---|---|
| `onboarding_get_state` | – | `OnboardingState` (`SPEC-U07/contracts/onboarding-state.schema.json`; bỏ `completedSteps`) | `E_PERMISSION`, `E_UNKNOWN` |
| `onboarding_set_state` | `{state: OnboardingState}` | `void` (ghi nguyên tử vào `%APPDATA%\LiteRAW\onboarding.json`) | `E_INVALID_ARG`, `E_PERMISSION`, `E_UNKNOWN` |
| `app_gpu_selftest` | `{budgetMs: u32}` (≤ 3 000) | `{tier:'A'\|'B'\|'C', warp, backend:'dx12'\|'vulkan'\|'warp', adapterName, ms}` | `E_GPU_UNAVAILABLE`, `E_GPU_DEVICE_LOST`, `E_TIMEOUT` |
| `samples_list` | – | `{id, file, bytes: u32, hasFace, license, source}[]` (`resources/samples/manifest.json`) | – |
| `samples_open` | `{id}` | `{path}` (bản sao trong `%LOCALAPPDATA%\LiteRAW\samples\`) | `E_NOT_FOUND`, `E_PERMISSION`, `E_EXPORT_DISK`, `E_UNKNOWN` |

## 12. License, Update, Privacy
| Command | Params | Return | Lỗi |
|---|---|---|---|
| `lic_get_status` | – | `{state:'trial'\|'licensed'\|'trial_expired'\|'revoked', edition?, features[], maxMajor?, trialDaysLeft?, activated:boolean, exportPolicy}` (SPEC-D04 §7) | |
| `lic_activate_file` | `{path}` / `lic_activate_text {text}` | `{status}` | `E_LICENSE_INVALID` |
| `lic_activate_online` | – (dùng license đã lưu; DEC-139) | `{status}` | `E_NETWORK_OFF`, `E_LICENSE_INVALID` |
| `lic_offline_request` / `lic_offline_complete` | – / `{code}` | Xem SPEC-D04 §7 (LRQ1 dài đúng 88 ký tự, trần 96 theo CHG-0114) | `E_LICENSE_INVALID` |
| `lic_deactivate` | | `{ok}` | |
| `upd_check` | `{channel?}` | `{available, version?, notes?}` | `E_NETWORK_OFF` |
| `upd_install` | | `{jobId}` (tải + xác minh + khởi động installer) | `E_UPDATE_SIGNATURE` |
| `priv_get_consent` / `priv_set_consent` | `{telemetry:boolean, crash:boolean}` | `{consentVersion}` | |
| `priv_preview_outbox` | | `{events[]}` (dữ liệu sẽ gửi) | |
| `priv_delete_my_data` | | `{requested}` | |

## 13. Kênh nhị phân & giao thức tùy chỉnh
| Kênh | Dùng cho | Định dạng |
|---|---|---|
| `Channel<Raw>` `dev_get_histogram` | histogram | `u32[4][256]` little-endian + header `{version,u16}` |
| `Channel<Raw>` `lib_thumbs_stream` (tùy chọn) | batch thumbnail | frame: `u32 imageId, u16 size, u32 len, bytes(JPEG/WebP)` |
| SharedBuffer (WebView2) | preview Mode B | header 32 B `{magic,w,h,stride,format,gen,version}` + RGBA8; ring 3 slot |
| `literaw://frame/{sessionId}/{gen}` | preview Mode C | `image/qoi` hoặc `image/jpeg`; `Cache-Control: no-store` |
| `literaw://thumb/{imageId}/{size}` | thumbnail `<img>` | WebP/JPEG; ETag = fast_hash+sidecar_hash |
| `literaw://mask/{sessionId}/{maskId}` | overlay mask | PNG 8-bit alpha / R8 |

## 14. Ví dụ luồng (sequence)
```mermaid
sequenceDiagram
  participant UI
  participant APP as literaw-app
  UI->>APP: dev_open_image {imageId}
  APP-->>UI: {sessionId, params, previewInit(embedded jpeg)}
  APP-->>UI: event dev://preview-frame {level:L3, final:false}
  APP-->>UI: event dev://preview-frame {level:L2, final:true}
  UI->>APP: dev_set_params {patch:{tone:{shadows:25}}}  (nhiều lần khi kéo)
  APP-->>UI: {paramsVersion:n}
  APP-->>UI: event dev://preview-frame {version:n, level:L3}
  UI->>APP: ret_apply_auto {level:'natural'}
  APP-->>UI: E_MODEL_REQUIRED
  UI->>APP: ai_model_download {modelId}
  APP-->>UI: ai://download-progress ... ai://model-ready
  UI->>APP: ret_apply_auto {level:'natural'}
  APP-->>UI: {layerIds, metrics}
```

## 15. Quản lý thay đổi hợp đồng
- Nguồn: `crates/literaw-app/src/commands/*.rs` dùng `specta`/`tauri-specta` để sinh `ui/src/lib/ipc/bindings.ts` (kiểm bằng CI: file sinh phải khớp, nếu không fail).
- Thay đổi tương thích (thêm trường tùy chọn/command mới): tăng minor `apiVersion`. Phá vỡ: tăng major + ghi CHANGELOG + cập nhật tài liệu này trong cùng PR.
- Mỗi command có test integration (Rust, mock GPU/AI) + contract test phía UI (mock `invoke`).
- Bảng thay đổi hợp đồng:
  - v0.2 (CHG-008): xóa `batch_apply_params`, `batch_auto_group` (chưa phát hành, không cầu nối); thêm bộ `batch_*`/`face_*`/hàng đợi; `exp_start.paramsSnapshot?`; `exp_queue_list` → `JobQueueState`; `job://paused`, `job://queue-changed`; mã lỗi `E_CONSENT_REQUIRED`, `E_INVALID_STATE`.
  - v0.2 (CHG-009): `settings_*` mới (`settings_load_report`, `settings_reset`), `gpu_list_adapters`, `gpu_select`, `cache_stats`, `paths_move`; **`app_clear_cache` đổi kiểu trả về `{freedBytes}` → `{jobId}` (thay đổi chữ ký)**; `kind` job mới; `E_TIMEOUT`; `apiVersion` tăng minor.
  - v0.2 (CHG-0027, T-U01-10): command mới `app_get_memory`; `apiVersion` 0.1.0 → 0.2.0.
  - v0.5 (CHG-0038, T-P11-18): `dev://render-state` thêm `state:'loading'`; event mới `dev://open-failed` (`error` không kèm `detail`); `apiVersion` 0.4.0 → 0.5.0.
  - v0.16 (CHG-0027, T-U01-12): event mới `app://open-paths` (+ tín hiệu UI `app://open-paths-ready`); `apiVersion` 0.15.0 → 0.16.0.
