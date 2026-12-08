//! ---- isrvscale ---- 플레이어 파일(playerdata·stats) 쓰기를 서버 스레드 밖에서 (정품 lx.j() saveAllPlayerData 는 서버 스레드에서
//! 그 자리에 쓴다 — 50명이면 900틱 저장 틱이 수십 ms 늘어난다. docs/lanes/rs-isrvscale.md).
//!
//! 쓰기 스레드 하나가 넣은 순서대로 쓴다. 바로 쓰기(나감 등)·읽기 전에는 [`wait`] 로 앞선 것을 다 쓴 뒤에 하므로
//! 디스크에 남는 내용·순서는 예전(그 자리에서 쓰기)과 같다. 직렬화(NBT·gzip·JSON)도 쓰기 스레드가 한다 — 값은 틱 안에서 떠 넘긴다.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

type Make = Box<dyn FnOnce() -> std::io::Result<Vec<u8>> + Send>;

enum Job {
    /// (경로, 만들기, 임시 파일 뒤 바꿔치기)
    Write(PathBuf, Make, bool),
    Barrier(Sender<()>),
}

fn tx() -> &'static Mutex<Sender<Job>> {
    static TX: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("isrv-fileio".into())
            .spawn(move || {
                while let Ok(j) = rx.recv() {
                    match j {
                        Job::Write(path, make, atomic) => {
                            let r = (|| {
                                let bytes = make()?;
                                if let Some(p) = path.parent() {
                                    std::fs::create_dir_all(p)?;
                                }
                                if atomic {
                                    let tmp = path.with_extension("dat.tmp");
                                    std::fs::write(&tmp, bytes)?;
                                    std::fs::rename(tmp, &path)
                                } else {
                                    std::fs::write(&path, bytes)
                                }
                            })();
                            if let Err(e) = r {
                                eprintln!("[isrv] 파일 쓰기 실패 {}: {e}", path.display());
                            }
                        }
                        Job::Barrier(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            })
            .expect("isrv-fileio 스레드");
        Mutex::new(tx)
    })
}

/// 넣은 순서대로 쓴다 (`atomic` = 임시 파일 `.dat.tmp` 에 쓰고 바꿔치기 — atp.a(wn) 처럼)
pub fn write(path: PathBuf, atomic: bool, make: impl FnOnce() -> std::io::Result<Vec<u8>> + Send + 'static) {
    if let Ok(g) = tx().lock() {
        let _ = g.send(Job::Write(path, Box::new(make), atomic));
    }
}

/// 앞서 넣은 쓰기가 다 끝날 때까지 기다린다 (읽기·바로 쓰기·flush 저장 앞)
pub fn wait() {
    let (dtx, drx) = channel();
    let sent = tx().lock().map(|g| g.send(Job::Barrier(dtx)).is_ok()).unwrap_or(false);
    if sent {
        let _ = drx.recv();
    }
}
