//! Every struct of the game headers has the C's size and field offsets in
//! q3game-mp (MISSIONPACK).
use q3game_mp as g;
include!("layout_mp.in");

#[test]
fn layout_missionpack() {
    q3ref_game::compare_layout(true, LAYOUT);
}
