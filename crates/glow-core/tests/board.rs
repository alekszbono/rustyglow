//! On the real controller: `cargo test --release -p glow-core --test board -- --ignored`. What was lit is put back.

use glow_core::board::Boards;
use glow_core::model::{Effect, Rgb, Setting};

#[test]
#[ignore = "needs a supported board and changes its lights for a moment"]
fn looks_are_taken_and_the_old_one_comes_back() {
    let mut boards = Boards::open().expect("open the controller");
    let before = boards.read().expect("read it");
    let blue = Setting { colors: vec![Rgb::new(0, 0, 255)], ..Setting::default() };
    let wave = Setting { effect: Effect::Wave, colors: vec![Rgb::new(255, 0, 0), Rgb::new(0, 255, 0)], ..blue.clone() };

    let mut all = before.clone();
    all.set_all(&blue);
    let mut one = all.clone();
    one.set(one.main().expect("a light"), &wave);
    let tried = [&all, &one].map(|l| {
        let r = boards.write(l, false);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        (r, boards.read())
    });
    // the same look as before, this time through the save path too
    boards.write(&before, true).expect("put the old look back");

    for ((written, read), sent) in tried.into_iter().zip([all, one]) {
        written.expect("write");
        for ((_, got), (_, asked)) in read.expect("read back").iter().zip(sent.iter()) {
            assert!(!got.known || got.setting == asked.setting, "{}", got.name);
        }
    }
    assert!(boards.read().expect("read") == before);
}
