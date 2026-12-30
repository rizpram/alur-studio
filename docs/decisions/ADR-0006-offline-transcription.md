# ADR-0006: Offline transcription runs in a second process

Status: **Accepted.** Date: 2026-12-30. The product owner chose Whisper
large-v3-turbo as the offline engine (ADR-0004). How it is built in was chosen
by Claude.

## Decision

* **whisper.cpp 1.8.3** (MIT) through whisper-rs 0.16 (Unlicense), linked into
  the app. Metal on macOS. Vulkan on Windows, behind the cargo feature
  `vulkan`, because building it needs the Vulkan SDK.
* **The model is not in the installer.** `ggml-large-v3-turbo-q5_0.bin` (MIT,
  574 MB) is fetched from Hugging Face when the first offline transcript is
  made. The page shows size and source first. The revision, the size and the
  SHA-256 are fixed in the code. A broken or stopped download goes on later.
* **The work runs in a second process** of the same program
  (`--transcribe-offline`). A graphics driver that crashes does not take the
  editor and its project along, stopping is immediate, and about 1 GB of
  memory is free again afterwards. If the graphics card fails, the same work
  starts again on the processor. When the editor is gone, the second process
  ends at its next progress line.
* **Only speech goes in.** A voice detector cuts the recording into stretches
  of up to 28 s at pauses. Whisper makes up text for silence, so it gets none.
* **Word times** come from the model's attention (DTW in whisper.cpp). A word
  ends at the next word, or where the voice stops.
* The Windows build needs a short target folder: the shader build of
  whisper.cpp nests folders past 260 characters. It also needs an older Vulkan
  SDK (1.4.313.2 in CI): the compiler in 1.4.370 refuses these shaders.
* **One language per recording**, Indonesian or English, heard at up to three
  places. English words inside Indonesian speech stay as they are spoken.
* Processor code is built for AVX2, not for the machine that compiles it.
  `.cargo/config.toml` holds this and the optimisation flags, which the Windows
  build otherwise loses.

## Evidence

Measured on 2026-12-30 with the real model, on 4 slow cores without a graphics
card, sound joined from FLEURS (Indonesian, read aloud) with pauses between:

| | result |
|---|---|
| Wrong words, 20 sentences, 401 words | 7.2 % |
| Start of the first word after a pause, 8 sentences | 0.02 s off in the middle case, 0.22 s at most |
| Start of every word, made speech with known times, 33 words | 0.05 s late in the middle case, 0.22 s at most |
| End of the last word before a pause, 8 sentences | about 0.3 s late, so the sound of the word is never cut off |
| Memory | about 1.05 GB |
| Speed | 2 times slower than the recording, without a graphics card |

The model's own times were 0.26 s late on the same made speech; the app
takes 0.2 s off and moves a word to where the voice sets in.

## Not proven

* Speed on the Mac mini M2 and the Legion.
* Real interviews, several people talking at once, and speech that mixes
  Indonesian and English.
* A recording where one person speaks only Indonesian and another only English:
  the less spoken language may come out translated.
