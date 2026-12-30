# ADR-0004: Automatic transcription

Status: **Accepted.** Date: 2026-12-30. The product owner chose Gemini first,
then Whisper large-v3-turbo for offline use. Only the Gemini part is built.

## Decision

* **Gemini Transcribe 1** through the Gemini API with the owner's own key.
  The model list is read from the account; `gemini-transcribe-1` is only the
  starting choice.
* **Offline later:** Whisper large-v3-turbo (MIT code and weights) through
  whisper.cpp, Metal on macOS and Vulkan on Windows.
* Keys live in the credential store of the system. `connections.json` in the
  app's settings folder holds names and choices only. On Linux, a development
  host, keys last until the app closes.
* Sound leaves the computer only after a consent box that names the recording,
  the receiver and the estimated cost. Only a mono 16 kHz FLAC copy is sent,
  without the recording's name; it is deleted from the service afterwards, also
  after a stop or an error.
* TLS comes from the system (Schannel, Security.framework, OpenSSL 3), so no
  crypto library with a licence question is bundled.

## Evidence

Word error rate in Indonesian, lower is better:

| | read sentences (FLEURS) | source |
|---|---|---|
| Gemini 3.5 Transcribe | 2.3 % | table on `huggingface.co/PixelML/sea-asr-id` |
| Whisper large-v3-turbo | 5.8 % | same table |
| Whisper large-v3-turbo, int8 | 8.5 % | own run, 48 clips, sherpa-onnx on CPU |
| Qwen3-ASR 0.6B, int8 | 19.0 % | own run, same clips |

Qwen3-ASR 1.7B does better than Whisper in published tests (4.9 % on the first
table), but its aligner has no Indonesian, so it gives no word times.

## Not proven

* No live run with a real key yet. Requests follow the public v1beta discovery
  document (revision 20261229) and are tested against a stand-in service. The
  real service was only reached with an invalid key, which it refused as
  expected.
* No Indonesian figure for Gemini Transcribe 1 was found. Interviews that mix
  Indonesian and English, and the accuracy of word times, are untested.
* Google documents a loss of accuracy with word times for the previous model.
* The estimated cost uses 0.19 USD per hour of sound, the paid price on
  2026-12-30.
