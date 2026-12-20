//! Penjadwalan pengingat tugas.
//!
//! Aturannya ditulis di satu tempat: pengingat hanya untuk tugas yang belum
//! selesai, punya waktu, dan belum pernah berbunyi.

use crate::model::Todo;
use serde::{Deserialize, Serialize};

/// Batas maksimum entri riwayat pengingat yang disimpan secara lokal.
pub const MAX_REMINDER_HISTORY: usize = 50;

/// Hasil akhir atau kejadian pada satu siklus pengingat tugas.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ReminderOutcome {
    #[default]
    Triggered,
    Snoozed,
    Done,
    MissedDnd,
}

/// Satu catatan riwayat pengingat yang disimpan di `reminder_history.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReminderHistoryEntry {
    pub task_id: String,
    pub text: String,
    pub due_at: i64,
    pub triggered_at: i64,
    #[serde(default)]
    pub outcome: ReminderOutcome,
}

/// Menyisipkan entri riwayat terbaru di urutan paling depan dan membatasi ukuran ke `cap`.
pub fn push_history(
    history: &mut Vec<ReminderHistoryEntry>,
    entry: ReminderHistoryEntry,
    cap: usize,
) {
    if cap == 0 {
        history.clear();
        return;
    }
    history.insert(0, entry);
    if history.len() > cap {
        history.truncate(cap);
    }
}

/// Menunda pengingat untuk tepat satu tugas terbuka sebanyak `minutes` menit dari `now_ms`.
///
/// Mengembalikan `false` jika tugas tidak ditemukan atau sudah selesai.
pub fn snooze_task(todos: &mut [Todo], task_id: &str, minutes: i64, now_ms: i64) -> bool {
    let Some(task) = todos.iter_mut().find(|t| t.id == task_id && !t.done) else {
        return false;
    };
    let delta_ms = minutes.saturating_mul(60_000);
    task.due_at = Some(now_ms.saturating_add(delta_ms));
    task.notified_at = None;
    true
}

/// Menandai tepat satu tugas sebagai selesai berdasarkan `task_id`.
///
/// Mengembalikan `false` jika tugas tidak ditemukan atau sudah selesai.
pub fn complete_task(todos: &mut [Todo], task_id: &str) -> bool {
    let Some(task) = todos.iter_mut().find(|t| t.id == task_id) else {
        return false;
    };
    if task.done {
        return false;
    }
    task.done = true;
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct DueReminder {
    pub task: Todo,
    /// Milidetik sampai waktunya tiba; negatif berarti sudah lewat.
    pub in_ms: i64,
}

/// Apakah tugas memiliki pengingat terjadwal yang masih aktif (belum selesai,
/// punya tenggat waktu, dan belum pernah berbunyi).
pub fn has_pending_reminder(task: &Todo) -> bool {
    !task.done && task.notified_at.is_none() && task.due_at.is_some()
}

/// Jumlah tugas dengan pengingat terjadwal yang belum selesai dan belum berbunyi.
pub fn pending_reminder_count(todos: &[Todo]) -> usize {
    todos.iter().filter(|t| has_pending_reminder(t)).count()
}

/// Tugas terdekat yang masih menunggu pengingat.
pub fn next_due(todos: &[Todo], now_ms: i64) -> Option<DueReminder> {
    let mut best: Option<DueReminder> = None;

    for task in todos {
        if !has_pending_reminder(task) {
            continue;
        }
        let Some(due) = task.due_at else { continue };
        let in_ms = due.saturating_sub(now_ms);
        if best.as_ref().is_none_or(|b| in_ms < b.in_ms) {
            best = Some(DueReminder {
                task: task.clone(),
                in_ms,
            });
        }
    }

    best
}

/// Pengingat yang waktunya sudah lewat tapi belum berbunyi — misalnya karena
/// aplikasi baru dinyalakan.
pub fn missed_reminders(todos: &[Todo], now_ms: i64) -> Vec<Todo> {
    let mut out: Vec<Todo> = todos
        .iter()
        .filter(|t| has_pending_reminder(t))
        .filter(|t| t.due_at.is_some_and(|due| due <= now_ms))
        .cloned()
        .collect();
    out.sort_by_key(|t| t.due_at.unwrap_or(i64::MAX));
    out
}

pub fn is_overdue(task: &Todo, now_ms: i64) -> bool {
    !task.done && task.due_at.is_some_and(|due| due < now_ms)
}

/// `HH:MM` → epoch ms untuk hari ini; kalau sudah lewat, pakai besok.
pub fn time_to_due_at(value: &str, now_ms: i64) -> Option<i64> {
    use chrono::{Local, NaiveTime, TimeZone};

    let value = value.trim();
    let (jam_raw, menit_raw) = value.split_once(':')?;
    if jam_raw.is_empty()
        || jam_raw.len() > 2
        || menit_raw.len() != 2
        || !jam_raw.bytes().all(|b| b.is_ascii_digit())
        || !menit_raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let jam: u32 = jam_raw.parse().ok()?;
    let menit: u32 = menit_raw.parse().ok()?;
    if jam > 23 || menit > 59 {
        return None;
    }

    let now = Local.timestamp_millis_opt(now_ms).earliest()?;
    let target = NaiveTime::from_hms_opt(jam, menit, 0)?;
    let hari_ini = now.date_naive().and_time(target);
    let mut due = Local.from_local_datetime(&hari_ini).earliest()?.timestamp_millis();

    if due <= now_ms {
        let besok = now.date_naive().succ_opt()?.and_time(target);
        due = Local.from_local_datetime(&besok).earliest()?.timestamp_millis();
    }

    Some(due)
}

/// Memindai token `@HH:MM` dari string input tugas dan mengekstrak epoch ms untuk pengingat.
///
/// Jika ditemukan token yang valid dan teks tugas yang tersisa tidak kosong, mengembalikan
/// `(teks_bersih, Some(due_ms))`. Jika tidak ada atau hanya berisi token `@HH:MM`, mengembalikan
/// `(raw.trim().to_string(), None)`.
pub fn extract_inline_due(raw: &str, now_ms: i64) -> (String, Option<i64>) {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if let Some((pos, due_ms)) = tokens.iter().enumerate().find_map(|(i, tok)| {
        if tok.starts_with('@') && tok.len() >= 4 {
            time_to_due_at(&tok[1..], now_ms).map(|due| (i, due))
        } else {
            None
        }
    }) {
        let mut remaining_tokens = tokens.clone();
        remaining_tokens.remove(pos);
        let cleaned = remaining_tokens.join(" ");
        let trimmed = cleaned.trim().to_string();
        if !trimmed.is_empty() {
            return (trimmed, Some(due_ms));
        }
    }
    (raw.trim().to_string(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tugas(id: &str, due: Option<i64>, done: bool, notified: Option<i64>) -> Todo {
        let mut t = Todo::new(id, "x", 0);
        t.due_at = due;
        t.done = done;
        t.notified_at = notified;
        t
    }

    #[test]
    fn memilih_tugas_terdekat() {
        let todos = vec![
            tugas("a", Some(5_000), false, None),
            tugas("b", Some(2_000), false, None),
            tugas("c", Some(9_000), false, None),
        ];
        let next = next_due(&todos, 0).unwrap();
        assert_eq!(next.task.id, "b");
        assert_eq!(next.in_ms, 2_000);
    }

    #[test]
    fn mengabaikan_selesai_tanpa_waktu_dan_sudah_diingatkan() {
        let todos = vec![
            tugas("selesai", Some(1_000), true, None),
            tugas("tanpa-waktu", None, false, None),
            tugas("sudah", Some(1_000), false, Some(500)),
            tugas("layak", Some(3_000), false, None),
        ];
        assert_eq!(next_due(&todos, 0).unwrap().task.id, "layak");
    }

    #[test]
    fn tanpa_tugas_layak_hasilnya_kosong() {
        let todos = vec![tugas("a", None, false, None)];
        assert!(next_due(&todos, 0).is_none());
    }

    #[test]
    fn in_ms_negatif_untuk_yang_terlewat() {
        let todos = vec![tugas("a", Some(1_000), false, None)];
        assert_eq!(next_due(&todos, 5_000).unwrap().in_ms, -4_000);
    }

    #[test]
    fn pengingat_terlewat_diurutkan() {
        let todos = vec![
            tugas("b", Some(3_000), false, None),
            tugas("a", Some(1_000), false, None),
            tugas("c", Some(9_000), false, None),
        ];
        let missed = missed_reminders(&todos, 5_000);
        assert_eq!(missed.len(), 2);
        assert_eq!(missed[0].id, "a");
        assert_eq!(missed[1].id, "b");
    }

    #[test]
    fn terlewat_mengabaikan_yang_selesai_dan_sudah_diingatkan() {
        let todos = vec![
            tugas("selesai", Some(1_000), true, None),
            tugas("sudah", Some(1_000), false, Some(1_000)),
        ];
        assert!(missed_reminders(&todos, 5_000).is_empty());
    }

    #[test]
    fn overdue_hanya_untuk_yang_belum_selesai() {
        assert!(is_overdue(&tugas("a", Some(1_000), false, None), 5_000));
        assert!(!is_overdue(&tugas("a", Some(1_000), true, None), 5_000));
        assert!(!is_overdue(&tugas("a", Some(9_000), false, None), 5_000));
        assert!(!is_overdue(&tugas("a", None, false, None), 5_000));
    }

    #[test]
    fn waktu_tidak_valid_ditolak() {
        let now = 1_700_000_000_000i64;
        assert!(time_to_due_at("25:00", now).is_none());
        assert!(time_to_due_at("12:60", now).is_none());
        assert!(time_to_due_at("abc", now).is_none());
        assert!(time_to_due_at("", now).is_none());
    }

    #[test]
    fn waktu_valid_menghasilkan_masa_depan() {
        let now = 1_700_000_000_000i64;
        let due = time_to_due_at("07:30", now).unwrap();
        assert!(due > now);
        // paling jauh 24 jam ke depan
        assert!(due - now <= 86_400_000);
    }

    #[test]
    fn test_extract_inline_due() {
        let now = 1_700_000_000_000i64;

        // Normal case with @HH:MM
        let (task, due) = extract_inline_due("Standup @09:30", now);
        assert_eq!(task, "Standup");
        assert!(due.is_some());
        assert!(due.unwrap() > now);

        // Preceding token
        let (task, due) = extract_inline_due("@14:00 Meeting with team", now);
        assert_eq!(task, "Meeting with team");
        assert!(due.is_some());

        // Middle token
        let (task, due) = extract_inline_due("Check code @16:45 before release", now);
        assert_eq!(task, "Check code before release");
        assert!(due.is_some());

        // @HH:MM alone without remaining text stays plain text
        let (task, due) = extract_inline_due("@09:30", now);
        assert_eq!(task, "@09:30");
        assert!(due.is_none());

        // Invalid time format or email ignored
        let (task, due) = extract_inline_due("contact email@bad:99 now", now);
        assert_eq!(task, "contact email@bad:99 now");
        assert!(due.is_none());

        let (task, due) = extract_inline_due("Task @25:00 invalid", now);
        assert_eq!(task, "Task @25:00 invalid");
        assert!(due.is_none());
    }

    #[test]
    fn pending_reminder_count_mengecualikan_selesai_dan_sudah_berbunyi() {
        let todos = vec![
            tugas("aktif-pending", Some(10_000), false, None),
            tugas("aktif-terlewat-belum-bunyi", Some(500), false, None),
            tugas("aktif-sudah-berbunyi", Some(10_000), false, Some(1_000)),
            tugas("selesai-punya-due", Some(10_000), true, None),
            tugas("selesai-sudah-berbunyi", Some(10_000), true, Some(1_000)),
            tugas("aktif-tanpa-due", None, false, None),
        ];

        assert_eq!(pending_reminder_count(&todos), 2);
        assert!(has_pending_reminder(&todos[0]));
        assert!(has_pending_reminder(&todos[1]));
        assert!(!has_pending_reminder(&todos[2]));
        assert!(!has_pending_reminder(&todos[3]));
        assert!(!has_pending_reminder(&todos[4]));
        assert!(!has_pending_reminder(&todos[5]));
    }

    #[test]
    fn snooze_task_hanya_mengubah_task_id_terbuka() {
        let mut todos = vec![
            tugas("a", Some(1_000), false, Some(1_500)),
            tugas("b", Some(2_000), false, Some(2_500)),
            tugas("done", Some(3_000), true, Some(3_500)),
        ];

        assert!(snooze_task(&mut todos, "a", 10, 10_000));
        assert_eq!(todos[0].due_at, Some(10_000 + 10 * 60_000));
        assert_eq!(todos[0].notified_at, None);

        // Task lain tidak ikut berubah.
        assert_eq!(todos[1].due_at, Some(2_000));
        assert_eq!(todos[1].notified_at, Some(2_500));

        // Task selesai dan ID tidak dikenal ditolak tanpa mutasi.
        assert!(!snooze_task(&mut todos, "done", 5, 10_000));
        assert_eq!(todos[2].due_at, Some(3_000));
        assert_eq!(todos[2].notified_at, Some(3_500));
        assert!(!snooze_task(&mut todos, "missing", 5, 10_000));
    }

    #[test]
    fn complete_task_hanya_menandai_id_yang_diminta() {
        let mut todos = vec![
            tugas("a", Some(1_000), false, None),
            tugas("b", Some(2_000), false, None),
        ];

        assert!(complete_task(&mut todos, "b"));
        assert!(!todos[0].done);
        assert!(todos[1].done);

        // Mengulang pada tugas yang sudah selesai atau ID hilang mengembalikan false.
        assert!(!complete_task(&mut todos, "b"));
        assert!(!complete_task(&mut todos, "tidak-ada"));
    }

    #[test]
    fn push_history_terbaru_di_depan_dan_dibatasi_cap() {
        let mut history = Vec::new();
        for i in 0..60i64 {
            push_history(
                &mut history,
                ReminderHistoryEntry {
                    task_id: format!("t{i}"),
                    text: format!("Task {i}"),
                    due_at: i * 1_000,
                    triggered_at: i * 1_000 + 500,
                    outcome: ReminderOutcome::Triggered,
                },
                MAX_REMINDER_HISTORY,
            );
        }

        assert_eq!(history.len(), MAX_REMINDER_HISTORY);
        assert_eq!(history[0].task_id, "t59");
        assert_eq!(history[MAX_REMINDER_HISTORY - 1].task_id, "t10");

        push_history(
            &mut history,
            ReminderHistoryEntry {
                task_id: "zero".into(),
                text: "Zero".into(),
                due_at: 0,
                triggered_at: 0,
                outcome: ReminderOutcome::Done,
            },
            0,
        );
        assert!(history.is_empty());
    }

    #[test]
    fn reminder_history_entry_serde_dan_default_outcome() {
        let entry = ReminderHistoryEntry {
            task_id: "t1".into(),
            text: "Standup".into(),
            due_at: 100_000,
            triggered_at: 101_000,
            outcome: ReminderOutcome::MissedDnd,
        };
        let raw = serde_json::to_string(&entry).expect("serialize");
        let back: ReminderHistoryEntry = serde_json::from_str(&raw).expect("deserialize");
        assert_eq!(back, entry);

        // Backward-compatibility: field outcome yang hilang memakai default Triggered.
        let legacy = r#"{"task_id":"t2","text":"Legacy","due_at":1,"triggered_at":2}"#;
        let parsed: ReminderHistoryEntry = serde_json::from_str(legacy).expect("legacy parse");
        assert_eq!(parsed.outcome, ReminderOutcome::Triggered);
    }
}
