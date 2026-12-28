//! Private diagnostics from the owned CPU child. Never forward the raw stream.
use autoference_core::runtime::KvPrecision;
use std::io::{self, Read};

pub(super) struct Cache {
    reader: io::PipeReader,
    remaining: usize,
    line: Vec<u8>,
    kind: &'static str,
    buffer: bool,
    matched: bool,
    pub(super) failed: bool,
    eof: bool,
}

impl Cache {
    pub(super) fn open(precision: KvPrecision) -> io::Result<(Self, io::PipeWriter)> {
        let (reader, writer) = io::pipe()?;
        rustix::fs::fcntl_setfl(&reader, rustix::fs::OFlags::NONBLOCK)?;
        let kind = match precision {
            KvPrecision::Q8_0 => "(q8_0):",
            KvPrecision::F16 => "(f16):",
        };
        Ok((
            Self {
                reader,
                remaining: 4 * 1024 * 1024,
                line: Vec::new(),
                kind,
                buffer: false,
                matched: false,
                failed: false,
                eof: false,
            },
            writer,
        ))
    }

    // Drain at monitor heartbeats, including while the model is loading.
    pub(super) fn drain(&mut self) -> bool {
        let mut bytes = [0; 8192];
        while !self.eof && !self.failed {
            match self.reader.read(&mut bytes) {
                Ok(0) => self.eof = true,
                Ok(n) if n <= self.remaining => {
                    self.remaining -= n;
                    for &byte in &bytes[..n] {
                        if byte == b'\n' {
                            if !self.record() {
                                self.failed = true;
                                break;
                            }
                            self.line.clear();
                        } else if self.line.len() < 16384 {
                            self.line.push(byte);
                        } else {
                            self.failed = true;
                            break;
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                _ => self.failed = true,
            }
        }
        !self.failed
    }

    pub(super) fn verified(&mut self, terminal: bool) -> bool {
        self.drain();
        !self.failed && self.matched && (!terminal || (self.eof && self.line.is_empty()))
    }

    // llama-kv-cache.cpp allocation records at REVIEWED_REVISION.
    fn record(&mut self) -> bool {
        let Ok(line) = std::str::from_utf8(&self.line) else {
            return false;
        };
        // A GGUF name can contain any of these words. Only classify the
        // producer and leading message fields, never the metadata payload.
        let mut fields = line.split_ascii_whitespace();
        let (stamp, level) = (fields.next(), fields.next());
        let mut prefix = fields.clone();
        match (prefix.next(), prefix.next(), prefix.next()) {
            (Some("llama_kv_cache:"), Some("size"), _)
            | (Some("llama_kv_cache:"), _, Some("KV"))
            | (Some("load_tensors:"), Some("offloading" | "offloaded"), _) => {}
            _ => return true,
        }
        if level != Some("I") || !stamp.is_some_and(timestamp) {
            return false;
        }
        let fields: Vec<_> = fields.collect();
        let rest = fields.as_slice();
        match rest {
            ["llama_kv_cache:", "CPU" | "CPU_Mapped", "KV", "buffer", "size", "=", size, "MiB"]
                if !self.buffer && positive(size) =>
            {
                self.buffer = true
            }
            ["llama_kv_cache:", "size", "=", size, "MiB", "(524288", "cells,", layers, "layers,", "1/1", "seqs),", "K", k, kb, "MiB,", "V", v, vb, "MiB"]
                if self.buffer
                    && !self.matched
                    && *k == self.kind
                    && *v == self.kind
                    && layers.parse::<u32>().is_ok_and(|n| n > 0)
                    && positive(size)
                    && positive(kb)
                    && positive(vb) =>
            {
                self.matched = true
            }
            ["load_tensors:", "offloading", "0", "repeating", "layers", "to", "GPU"] => {}
            ["load_tensors:", "offloaded", count, "layers", "to", "GPU"]
                if count
                    .strip_prefix("0/")
                    .is_some_and(|s| s.parse::<u32>().is_ok_and(|n| n > 0)) => {}
            _ => return false,
        }
        true
    }
}

// common/log.cpp uses minutes.seconds.millis.micros.
fn timestamp(s: &str) -> bool {
    let mut parts = s.split('.');
    [0, 2, 3, 3].into_iter().all(|width| {
        parts.next().is_some_and(|part| {
            !part.is_empty()
                && (width == 0 || part.len() == width)
                && part.bytes().all(|b| b.is_ascii_digit())
        })
    }) && parts.next().is_none()
}

fn positive(s: &str) -> bool {
    s.split_once('.').is_some_and(|(whole, frac)| {
        !whole.is_empty()
            && frac.len() == 2
            && whole
                .bytes()
                .chain(frac.bytes())
                .all(|b| b.is_ascii_digit())
            && s.bytes().any(|b| matches!(b, b'1'..=b'9'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const BUFFER: &str = "0.01.002.003 I llama_kv_cache:        CPU KV buffer size =  256.00 MiB\n";
    const SUMMARY: &str = "0.01.002.004 I llama_kv_cache: size =  256.00 MiB (524288 cells,  32 layers,  1/1 seqs), K (f16):  128.00 MiB, V (f16):  128.00 MiB\n";

    #[test]
    fn fragmented_evidence_needs_eof_and_no_late_contradiction() {
        for suffix in [
            "",
            BUFFER,
            SUMMARY,
            "partial",
            "0.02.001.001 I load_tensors: offloaded 1/33 layers to GPU\n",
        ] {
            let (mut cache, mut writer) = Cache::open(KvPrecision::F16).unwrap();
            for chunk in format!("{BUFFER}{SUMMARY}").as_bytes().chunks(7) {
                writer.write_all(chunk).unwrap();
                assert!(cache.drain());
            }
            assert!(cache.verified(false));
            assert!(!cache.verified(true));
            writer.write_all(suffix.as_bytes()).unwrap();
            drop(writer);
            assert_eq!(cache.verified(true), suffix.is_empty());
        }
    }

    #[test]
    fn only_allocation_producers_can_supply_or_contradict_cache_records() {
        let metadata = "0.00.120.001 I llama_model_loader: - kv 1: general.name str = offloading demo KV buffer size\n";
        for (records, valid) in [
            (format!("{metadata}{BUFFER}{SUMMARY}"), true),
            (format!("{metadata}{SUMMARY}"), false),
            (format!("{BUFFER}{SUMMARY}0.02.001.001 I llama_kv_cache: CUDA0 KV buffer size = invalid\n"), false),
            (format!("{BUFFER}{SUMMARY}0.02.001.001 I load_tensors: offloading output layer to GPU\n"), false),
        ] {
            let (mut cache, mut writer) = Cache::open(KvPrecision::F16).unwrap();
            writer.write_all(records.as_bytes()).unwrap();
            drop(writer);
            assert_eq!(cache.verified(true), valid);
        }
    }

    #[test]
    fn context_types_and_stream_bounds_are_mandatory() {
        for (prefix, summary, limit) in [
            ("".to_owned(), SUMMARY.to_owned(), 4096),
            (BUFFER.to_owned(), SUMMARY.replacen("f16", "q8_0", 1), 4096),
            (BUFFER.to_owned(), SUMMARY.replace("524288", "4096"), 4096),
            (BUFFER.to_owned(), SUMMARY.replace("128.00", "0.00"), 4096),
            (BUFFER.to_owned(), SUMMARY.to_owned(), 64),
            (
                format!("{}\n{BUFFER}", "a".repeat(16385)),
                SUMMARY.to_owned(),
                32768,
            ),
        ] {
            let (mut cache, mut writer) = Cache::open(KvPrecision::F16).unwrap();
            cache.remaining = limit;
            for chunk in format!("{prefix}{summary}").as_bytes().chunks(1024) {
                writer.write_all(chunk).unwrap();
                if !cache.drain() {
                    break;
                }
            }
            drop(writer);
            assert!(!cache.verified(true));
        }
    }
}
