//! Edit errors as Indonesian text for the UI: what failed, then what to do.
//! The core keeps English messages for logs and tests.

use alur_core::edit::EditError;
use alur_core::history::{SnapshotError, TxError};
use alur_core::model::StreamKind;

pub fn edit(e: &EditError) -> String {
    use EditError::*;
    match e {
        TrackNotFound(_) => "Track tujuan tidak ada lagi. Pilih track lain.".into(),
        ClipNotFound(_) => "Klip itu sudah tidak ada di timeline. Pilih klip lain.".into(),
        AssetNotFound(_) => "Media itu tidak ada di proyek. Impor dulu filenya.".into(),
        SyncGroupNotFound(_) => "Grup sinkron tidak ditemukan. Sinkronkan ulang kameranya.".into(),
        TrackLocked(t) => format!("Track {t} terkunci. Buka kuncinya dulu."),
        RippleWouldDesyncLockedTrack(t) => format!(
            "Track {t} terkunci, jadi merapatkan timeline akan membuatnya tidak sinkron. Buka kuncinya dulu."
        ),
        KindMismatch => "Jenis media tidak cocok dengan track tujuan.".into(),
        MissingStream(StreamKind::Video) => "Media ini tidak punya gambar.".into(),
        MissingStream(StreamKind::Audio) => "Media ini tidak punya audio.".into(),
        SourceOutOfRange { media, .. } => format!(
            "Rekaman sumbernya tidak cukup panjang untuk edit ini (panjangnya {:.2} detik).",
            media.to_f64()
        ),
        NotOnFrameBoundary(_) => "Posisi edit tidak tepat di batas frame.".into(),
        InvalidDuration => "Klip akan menjadi kosong atau mulai sebelum awal timeline.".into(),
        StoryLockViolation(l) => format!("Bagian \"{l}\" terkunci dari Alur AI."),
        NotAllowedForAi(_) => "Alur AI tidak boleh melakukan perubahan ini.".into(),
        Overlap(t) => format!("Tidak ada ruang di track {t}: klip akan bertumpuk dengan klip di sebelahnya."),
        RippleConflict(t) => format!(
            "Tidak bisa dirapatkan karena track {t} masih berisi klip di rentang yang sama."
        ),
        DuplicateId(_) => "Item itu sudah ada di timeline.".into(),
        NoAdjacentClip => "Tidak ada klip yang menempel di ujung klip ini, jadi titik potongnya tidak bisa digeser.".into(),
        NestedNotFound(_) => "Isi compound clip tidak ditemukan.".into(),
        NestingCycle(_) => "Compound clip tidak bisa berisi dirinya sendiri.".into(),
        NotCompound(_) => "Klip ini bukan compound clip.".into(),
        StoryBeatNotFound(_) => "Bagian cerita itu sudah tidak ada.".into(),
        StoryBeatTaken => "Sudah ada bagian cerita yang mulai di frame ini. Geser playhead dulu.".into(),
        MarkerNotFound(_) => "Marker itu sudah tidak ada.".into(),
        BadSetting => "Nilainya di luar batas yang bisa dipakai.".into(),
        LinkedLengths => "Klip gambar dan suara pasangannya harus mulai dan selesai bersama. Samakan dulu ujungnya.".into(),
        EmptyTitle => "Isi nama bagian cerita dulu.".into(),
        Invariant(d) => format!("Edit dibatalkan karena timeline akan rusak ({d})."),
    }
}

pub fn tx(e: TxError) -> String {
    match e {
        TxError::Command { source, .. } => edit(&source),
        TxError::NothingToUndo => "Tidak ada yang bisa diurungkan.".into(),
        TxError::NothingToRedo => "Tidak ada yang bisa diulangi.".into(),
        TxError::SequenceNotFound(_) => "Sequence tidak ditemukan.".into(),
        TxError::LastSequence => "Ini satu-satunya sequence di proyek, jadi tidak bisa dihapus.".into(),
    }
}

pub fn snapshot(e: SnapshotError) -> String {
    match e {
        SnapshotError::EmptyName => "Isi nama versi dulu.".into(),
        SnapshotError::SnapshotNotFound(_) => "Versi itu sudah dihapus.".into(),
        SnapshotError::SequenceNotFound(_) => "Sequence untuk versi ini sudah tidak ada.".into(),
        SnapshotError::Invalid(d) => {
            format!("Isi versi ini rusak, jadi timeline tidak diubah ({d}).")
        }
    }
}

/// Why a transcription or a connection test stopped, and what to do.
pub fn speech(e: &alur_media::speech::Fail) -> String {
    use alur_media::speech::Fail::*;
    match e {
        Cancelled => "Dihentikan.".into(),
        Key => "Kunci API ini ditolak Google. Periksa atau ganti kuncinya di Koneksi AI.".into(),
        Denied => "Kunci ini tidak diizinkan memakai Gemini API. Periksa izin kuncinya di Google AI Studio.".into(),
        Quota => "Jatah pemakaian Gemini untuk kunci ini habis. Coba lagi nanti, atau aktifkan penagihan di Google AI Studio.".into(),
        Busy => "Layanan Gemini sedang sibuk. Coba lagi beberapa menit lagi.".into(),
        Network => "Gemini tidak bisa dihubungi. Periksa sambungan internet, lalu coba lagi.".into(),
        Model => "Model transkrip itu tidak tersedia untuk akun ini. Tekan Uji di Koneksi AI untuk memuat daftar terbaru.".into(),
        Blocked => "Gemini menolak memproses rekaman ini.".into(),
        NoSpeech => "Gemini tidak menemukan ucapan di rekaman ini.".into(),
        Incomplete => "Transkripnya terpotong sebelum rekaman selesai, jadi tidak disimpan. Coba lagi, atau bagi rekamannya jadi lebih pendek.".into(),
        Other(d) => format!("Transkrip gagal dibuat ({d})."),
    }
}

/// How long an offline transcript took and what worked on it.
pub fn heard_on(took: std::time::Duration, card: Option<&str>) -> String {
    let s = took.as_secs().max(1);
    let time = if s < 60 { format!("{s} detik") } else { format!("{} menit {} detik", s / 60, s % 60) };
    format!(", {time} dengan {}", card.map_or("prosesor".into(), |c| format!("kartu grafis {c}")))
}

/// Why an offline transcription stopped, and what to do.
pub fn whisper(e: &alur_media::whisper::Fail) -> String {
    use alur_media::whisper::Fail::*;
    match e {
        Cancelled => "Dihentikan.".into(),
        Network => "Unduhan model terputus. Periksa sambungan internet, lalu tekan Buat transkrip lagi. Unduhannya dilanjutkan, tidak diulang.".into(),
        Damaged => "Model yang diunduh rusak, jadi dibuang. Tekan Buat transkrip untuk mengunduhnya lagi.".into(),
        Model => "Model offline tidak bisa dimuat. Tutup aplikasi lain yang berat lalu coba lagi. Kalau tetap gagal, hapus modelnya di Koneksi AI supaya diunduh ulang.".into(),
        Processor => "Prosesor komputer ini terlalu lama untuk transkrip offline. Pakai Gemini.".into(),
        Driver => "Driver kartu grafis komputer ini belum lengkap (Vulkan tidak ditemukan). Pasang driver terbaru, lalu coba lagi.".into(),
        NoSpeech => "Tidak ada ucapan yang ditemukan di rekaman ini.".into(),
        Crashed => "Mesin transkrip offline berhenti sendiri. Tutup aplikasi lain yang berat, lalu coba lagi.".into(),
        Other(d) => format!("Transkrip gagal dibuat ({d})."),
    }
}
