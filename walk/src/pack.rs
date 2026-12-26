//! exe の後ろにデータを付ける・取り出す。
//!
//! 並び: `元の exe` `データ（zlib）` `データの長さ（u64、リトルエンディアン）` `目印（16 バイト）`。
//! Windows は、exe の後ろに余分なバイトがあっても気にせずに動かす。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use agentcad_app::error::{Error, Result};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

const MARK: &[u8; 16] = b"AGENTCAD-WALK/1\n";
const TAIL: u64 = 8 + MARK.len() as u64;

/// `shell`（exe の中身）の後ろに `data` を付けたもの。
pub fn attached(shell: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    if shell.ends_with(MARK) {
        return Err(Error::new("ウォークスルーの exe からは書き出せません"));
    }
    let mut packed = ZlibEncoder::new(Vec::new(), Compression::default());
    let packed = packed.write_all(data).and_then(|()| packed.finish());
    let packed = packed.map_err(|e| Error(format!("データを縮められません: {e}")))?;
    let length = (packed.len() as u64).to_le_bytes();
    Ok([shell, &packed, &length, MARK].concat())
}

/// `exe` の後ろに付いているデータ。付いていなければ `None`、付いているのに読めなければエラー。
pub fn read(exe: &Path) -> Result<Option<Vec<u8>>> {
    let failed = |e: std::io::Error| Error(format!("部屋のデータを読めません: {e}"));
    let mut file = File::open(exe).map_err(failed)?;
    let size = file.metadata().map_err(failed)?.len();
    if size < TAIL {
        return Ok(None);
    }
    let mut tail = [0; TAIL as usize];
    file.seek(SeekFrom::Start(size - TAIL)).map_err(failed)?;
    file.read_exact(&mut tail).map_err(failed)?;
    let (length, mark) = tail.split_at(8);
    if mark != MARK {
        return Ok(None);
    }
    let length = length.iter().rev().fold(0, |n, &b| n << 8 | u64::from(b));
    let Some(start) = (size - TAIL).checked_sub(length) else {
        return Err(Error::new("部屋のデータが壊れています"));
    };
    file.seek(SeekFrom::Start(start)).map_err(failed)?;
    let mut data = Vec::new();
    ZlibDecoder::new(file.take(length))
        .read_to_end(&mut data)
        .map_err(failed)?;
    Ok(Some(data))
}
