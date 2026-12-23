---
title: AI and privacy
order: 13
keywords: [ai, model, gpu, cpu, offline, privacy, licence]
locale_status: draft
---
# AI & privacy

## AI models {#mo-hinh-ai}
AI in LiteRAW Studio runs entirely on your PC. A model is a pre-trained weights file used for subject, sky, skin and hair masks, and for denoise.
Your photos are not sent over the network for AI processing.

## Downloading a model {#tai-mo-hinh}
The first time you use an AI feature, the app asks whether to download the model. The dialog shows the size and the licence.
1. Click **Download** and wait for the progress bar.
2. The model's integrity is checked before use. If that fails, download it again.
**Note:** once downloaded, AI features work without a network connection.

## Offline mode {#che-do-ngoai-tuyen}
Turn on **Offline mode** in Settings so the app makes no network calls, including model downloads.
1. On another PC with internet access, download the offline model pack.
2. In the model download dialog or **Manage AI models**, click **Import from offline pack**.
**Note:** features that need a missing model report an error instead of downloading it.

## Choosing a GPU for AI {#chon-gpu-cho-ai}
By default **AI device** is Auto, which is usually the best choice.
- Pick **CPU** if GPU drivers fail or the PC overheats. CPU is slower but gives similar results.
- Turn on **Use FP32** if you need exact comparison. It is slower and uses twice the VRAM.

**When you see "AI is running on CPU":** the GPU failed, so the app switched to CPU. Photos still process normally, just more slowly. Update your GPU driver and restart the app to try again.

## Model licences {#giay-phep-mo-hinh}
Each model has its own licences for code, weights and training data. See details and attributions under **About > AI models & licences**.
