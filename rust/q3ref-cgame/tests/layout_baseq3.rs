//! Every struct of the cgame headers (cg_local.h, cg_public.h, tr_types.h,
//! ui_shared.h) has the C's size and field offsets in q3cgame (baseq3).
use q3cgame as g;
include!("layout_base.in");

#[test]
fn layout_baseq3() {
    q3ref_cgame::compare_layout(false, LAYOUT);
}
