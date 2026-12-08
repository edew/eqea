//! Every struct of the cgame headers has the C's size and field offsets in
//! q3cgame-mp (MISSIONPACK).
use q3cgame_mp as g;
include!("layout_mp.in");

#[test]
fn layout_missionpack() {
    q3ref_cgame::compare_layout(true, LAYOUT);
}
