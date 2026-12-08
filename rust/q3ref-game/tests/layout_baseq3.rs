//! Every struct of the game headers (q_shared.h, bg_public.h, g_public.h,
//! g_local.h, botlib.h, be_*.h, ai_*.h ...) has the C's size and field
//! offsets in q3game (baseq3).
use q3game as g;
include!("layout_base.in");

#[test]
fn layout_baseq3() {
    q3ref_game::compare_layout(false, LAYOUT);
}
