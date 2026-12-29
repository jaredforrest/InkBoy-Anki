//! Opt-in USB serial fixture. No command dispatcher is linked in production.
use core::ffi::CStr;
const TEST: &CStr = c"/sdcard/inkboy-test/test.cfg";
const LIVE: &CStr = c"/sdcard/inkboy/standalone.cfg";
const MAX_UPLOAD: usize = 2_000_000;

#[derive(Debug, PartialEq, Eq)]
enum Command<'a> {
    Mount,
    Memory,
    Benchmark(bool),
    Put(&'a [u8], usize),
    #[cfg(not(feature = "physical-baseline"))]
    Local,
    #[cfg(not(feature = "physical-baseline"))]
    Live,
    #[cfg(not(feature = "physical-baseline"))]
    Cleanup,
}
fn parse(line: &[u8]) -> Option<Command<'_>> {
    match line {
        b"mount" => Some(Command::Mount),
        b"mem" => Some(Command::Memory),
        b"bench" => Some(Command::Benchmark(false)),
        b"bench-dither" => Some(Command::Benchmark(true)),
        #[cfg(not(feature = "physical-baseline"))]
        b"anki" => Some(Command::Local),
        #[cfg(not(feature = "physical-baseline"))]
        b"live" => Some(Command::Live),
        #[cfg(not(feature = "physical-baseline"))]
        b"cleanup" => Some(Command::Cleanup),
        _ => {
            let mut args = core::str::from_utf8(line).ok()?.split_ascii_whitespace();
            if args.next() != Some("put") {
                return None;
            }
            let name = args.next()?.as_bytes();
            let size = args.next()?.parse().ok()?;
            if args.next().is_some() {
                return None;
            }
            Some(Command::Put(name, size))
        }
    }
}

// Return only complete commands. Reject the entire line on overflow so its
// tail cannot become a second command.
struct Line {
    data: [u8; 128],
    used: usize,
}
impl Line {
    fn new() -> Self {
        Self {
            data: [0; 128],
            used: 0,
        }
    }
    fn push(&mut self, b: u8) -> Option<&[u8]> {
        if matches!(b, b'\n' | b'\r') {
            let n = core::mem::take(&mut self.used);
            return (n > 0 && n < 128).then(|| &self.data[..n]);
        }
        if self.used < 128 {
            self.data[self.used] = b;
            self.used += 1;
        }
        None
    }
}

fn destination<'a>(name: &[u8], size: usize, out: &'a mut [u8; 128]) -> Option<&'a CStr> {
    if !(1..=MAX_UPLOAD).contains(&size) {
        return None;
    }
    match name {
        b"test.cfg" => Some(TEST),
        b"standalone.cfg" => Some(LIVE),
        b"font-10.ibf" | b"font-12.ibf" | b"font-14.ibf" | b"font-16.ibf" | b"font-18.ibf"
        | b"font-20.ibf" | b"font-24.ibf" | b"font-28.ibf" | b"font-32.ibf" | b"font-40.ibf"
        | b"font-48.ibf" | b"font-64.ibf" => {
            let base = b"/sdcard/inkboy/fonts/";
            let end = base.len() + name.len();
            out[..base.len()].copy_from_slice(base);
            out[base.len()..end].copy_from_slice(name);
            out[end] = 0;
            CStr::from_bytes_with_nul(&out[..=end]).ok()
        }
        _ => None,
    }
}

// A short read is normal. A zero/negative read, excess length, or short
// file write leaves the existing file unchanged.
fn transfer(
    size: usize,
    mut read: impl FnMut(&mut [u8]) -> i32,
    mut write: impl FnMut(&[u8]) -> usize,
) -> usize {
    let mut data = [0; 512];
    let mut total = 0;
    while total < size {
        let wanted = (size - total).min(data.len());
        let count = read(&mut data[..wanted]);
        if count <= 0 || count as usize > wanted {
            break;
        }
        let bytes = &data[..count as usize];
        if write(bytes) != bytes.len() {
            break;
        }
        total += bytes.len();
    }
    total
}

#[cfg(all(target_arch = "xtensa", feature = "app", feature = "physical-test"))]
mod device;
#[cfg(not(feature = "physical-baseline"))]
pub(crate) mod settings;
#[cfg(test)]
mod tests;
