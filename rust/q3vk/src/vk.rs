//! The draw state's types, with the names and values the renderer has used
//! since the backend was ash's Vulkan: the renderer states its draws in
//! Vulkan's terms (the order of its comparisons and operations is GL's, by
//! number). They are plain values here; device.rs turns them into wgpu's.

/// Defines a Vulkan-style enum: a newtype over its raw number, with the
/// values as associated constants.
macro_rules! raw_enum {
    ($(#[$m:meta])* $name:ident { $($c:ident = $v:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
        pub struct $name(i32);
        impl $name {
            $(pub const $c: $name = $name($v);)*
            pub const fn as_raw(self) -> i32 {
                self.0
            }
            pub const fn from_raw(v: i32) -> Self {
                $name(v)
            }
        }
    };
}

raw_enum!(CompareOp {
    NEVER = 0,
    LESS = 1,
    EQUAL = 2,
    LESS_OR_EQUAL = 3,
    GREATER = 4,
    NOT_EQUAL = 5,
    GREATER_OR_EQUAL = 6,
    ALWAYS = 7,
});

raw_enum!(StencilOp {
    KEEP = 0,
    ZERO = 1,
    REPLACE = 2,
    INCREMENT_AND_CLAMP = 3,
    DECREMENT_AND_CLAMP = 4,
    INVERT = 5,
    INCREMENT_AND_WRAP = 6,
    DECREMENT_AND_WRAP = 7,
});

raw_enum!(BlendFactor {
    ZERO = 0,
    ONE = 1,
    SRC_COLOR = 2,
    ONE_MINUS_SRC_COLOR = 3,
    DST_COLOR = 4,
    ONE_MINUS_DST_COLOR = 5,
    SRC_ALPHA = 6,
    ONE_MINUS_SRC_ALPHA = 7,
    DST_ALPHA = 8,
    ONE_MINUS_DST_ALPHA = 9,
    SRC_ALPHA_SATURATE = 14,
});

raw_enum!(
    /// Which faces to cull; FRONT_AND_BACK draws no triangles
    CullModeFlags {
        NONE = 0,
        FRONT = 1,
        BACK = 2,
        FRONT_AND_BACK = 3,
    }
);

raw_enum!(Filter {
    NEAREST = 0,
    LINEAR = 1,
});

raw_enum!(SamplerMipmapMode {
    NEAREST = 0,
    LINEAR = 1,
});

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Offset2D {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Extent2D {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Rect2D {
    pub offset: Offset2D,
    pub extent: Extent2D,
}

/// A viewport, in pixels from the frame's top left. A negative height
/// flips y, as Vulkan's does: the renderer's GL y-up viewport is one.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}
