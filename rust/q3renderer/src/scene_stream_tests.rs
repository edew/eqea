//! scene_stream.rs's tests: the file format round-trips, and no byte string
//! makes the decoder panic, hang or allocate what the file does not hold.
//! `Q3_FUZZ_ITERS=200000 cargo test --release -p q3renderer --lib scene_stream`
//! runs the fuzzing longer.

use super::*;
use q3core::prng::{guarded, iterations, seed, Rng};

/// One of every event, with values from `r`
fn sample(r: &mut Rng) -> Vec<Event> {
    let raw = |r: &mut Rng| Raw {
        x: 1,
        y: 2,
        w: 3,
        h: 4,
        cols: 2,
        rows: 2,
        client: r.below(2) as i32,
        dirty: true,
        data: r.bytes(12),
    };
    let mut e = refEntity_t::default();
    e.origin = [r.f32_bits(), 2.0, 3.0];
    e.hModel = r.below(100) as i32;
    let mut fd = refdef_t::default();
    fd.width = 640;
    fd.time = r.below(100000) as i32;
    let v = polyVert_t { xyz: [1.0, r.f32_bits(), 3.0], st: [0.5, 0.25], modulate: [1, 2, 3, 4] };
    vec![
        Event::Cvars(vec![("r_gamma".into(), "1.5".into()), ("r_mode".into(), "3".into())]),
        Event::BeginRegistration,
        Event::Register(0, "models/players/sarge/head.md3".into(), 7),
        Event::Register(2, "gfx/2d/bigchars".into(), 12),
        Event::LoadWorld("maps/q3dm1.bsp".into()),
        Event::EndRegistration,
        Event::RegisterFont("fonts/smallfont".into(), 16),
        Event::RemapShader("a".into(), "b".into(), Some("0.5".into())),
        Event::RemapShader("a".into(), "b".into(), None),
        Event::BeginFrame(0),
        Event::ClearScene,
        Event::AddRefEntity(e),
        Event::AddPoly { shader: 3, polys: 1, verts: vec![v, v, v] },
        Event::AddLight { additive: true, org: [1.0, 2.0, 3.0], intensity: 200.0, rgb: [1.0, 0.5, 0.0] },
        Event::RenderScene(fd),
        Event::SetColor(Some([1.0, 0.0, 0.5, 1.0])),
        Event::SetColor(None),
        Event::StretchPic { rect: [0.0, 0.0, 640.0, 480.0, 0.0, 0.0, 1.0, 1.0], shader: 5 },
        Event::StretchRaw(raw(r)),
        Event::UploadCinematic(raw(r)),
        Event::InTime(123456),
        Event::InDebugSurface(vec![(1, vec![[0.0, 1.0, 2.0], [3.0, 4.0, 5.0]]), (2, vec![])]),
        Event::InCinematic(Some(raw(r))),
        Event::InCinematic(None),
        Event::EndFrame,
        Event::Screenshot(None),
        Event::Screenshot(Some("silent".into())),
        Event::Shutdown(true),
    ]
}

#[test]
fn roundtrip() {
    for i in 0..iterations(50) {
        let events = sample(&mut Rng::new(i as u64));
        let bytes = encode(&events);
        let back = decode(&bytes).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(back.len(), events.len());
        assert_eq!(encode(&back), bytes, "the events differ after a round trip");
    }
}

#[test]
fn truncated_streams_are_errors() {
    let bytes = encode(&sample(&mut Rng::new(1)));
    let cuts = (0..bytes.len()).filter(|&n| decode(&bytes[..n]).is_err()).count();
    // a cut between two events is a shorter stream, any other is an error
    assert!(cuts > bytes.len() / 2);
}

#[test]
fn mutated_and_random_streams() {
    let base = encode(&sample(&mut Rng::new(2)));
    for i in 0..iterations(5000) {
        let s = seed(0x5c3, i);
        let mut r = Rng::new(s);
        let d = if r.bool() {
            let mut d = MAGIC.to_vec();
            let n = r.below(300);
            d.extend(r.bytes(n));
            d
        } else {
            r.mutate(&base)
        };
        guarded(s, i, || {
            let _ = decode(&d);
        });
    }
}
