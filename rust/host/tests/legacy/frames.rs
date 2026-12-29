use inkboy_core::frame::{
    LatestFrame, PACKED_BYTES, latest_frame_copy, latest_frame_publish, latest_frame_seed,
};
use std::{
    mem::MaybeUninit,
    thread,
    time::{Duration, Instant},
};

const LAST: u32 = 30_000;
type Image = [u32; PACKED_BYTES / 4];

fn image(number: u32) -> Image {
    std::array::from_fn(|index| number ^ index as u32)
}

// SAFETY: the only writer moves into a scoped thread. The mailbox stays at
// its original address until join, and the consumer only uses the copy API.
struct Writer(*mut LatestFrame);
unsafe impl Send for Writer {}
impl Writer {
    fn publish(self) {
        let mut pixels = [0; PACKED_BYTES / 4];
        for number in 1..=LAST {
            for (index, word) in pixels.iter_mut().enumerate() {
                *word = number ^ index as u32;
            }
            // SAFETY: complete local image, single producer.
            unsafe { latest_frame_publish(self.0, pixels.as_ptr().cast()) };
            if number % 17 == 0 {
                thread::yield_now();
            }
        }
    }
}

#[test]
fn latest_frame() {
    let mut storage = MaybeUninit::<LatestFrame>::uninit();
    let mailbox = storage.as_mut_ptr();
    let read = || {
        let mut pixels: Image = [0; PACKED_BYTES / 4];
        // SAFETY: one reader, fully sized output, only called after seed.
        unsafe { latest_frame_copy(mailbox, pixels.as_mut_ptr().cast()) };
        pixels
    };
    // SAFETY: no other threads access the mailbox during setup.
    unsafe {
        latest_frame_seed(mailbox, image(0).as_ptr().cast());
        assert_eq!(read(), image(0));
        latest_frame_publish(mailbox, image(1).as_ptr().cast());
        latest_frame_publish(mailbox, image(2).as_ptr().cast());
        assert_eq!(read(), image(2));
        latest_frame_seed(mailbox, image(0).as_ptr().cast());
    }
    thread::scope(|scope| {
        let writer = Writer(mailbox);
        scope.spawn(move || writer.publish());
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut previous = 0;
        while previous < LAST {
            assert!(Instant::now() < deadline, "frame consumer stalled");
            let pixels = read();
            let number = pixels[0];
            assert!((previous..=LAST).contains(&number));
            assert_eq!(pixels, image(number));
            previous = number;
            if number % 13 == 0 {
                thread::yield_now();
            }
        }
    });
    // SAFETY: the producer has joined before the new game starts.
    unsafe { latest_frame_seed(mailbox, image(42).as_ptr().cast()) };
    assert_eq!(read(), image(42));
}
