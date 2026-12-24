//! Meshes are drawn to a multisampled target that is reused every frame.
//!
//! The fault this guards against only shows on OpenGL:
//!
//! ```text
//! WGPU_BACKEND=gl cargo test -p iced_wgpu --test msaa_resolve
//! ```
use iced_wgpu::Renderer;
use iced_wgpu::core::renderer::{self, Headless, Renderer as _};
use iced_wgpu::core::{Color, Rectangle, Size, Transformation};
use iced_wgpu::graphics::color;
use iced_wgpu::graphics::mesh::{Indexed, Mesh, Renderer as _, SolidVertex2D};

const SIZE: Size<u32> = Size::new(64, 64);

/// A square of 16 pixels, clipped to itself, as a small canvas widget draws.
fn square(x: f32, y: f32) -> Mesh {
    let vertex = |x, y| SolidVertex2D {
        position: [x, y],
        color: color::pack(Color::WHITE),
    };

    Mesh::Solid {
        buffers: Indexed {
            vertices: vec![
                vertex(x, y),
                vertex(x + 16.0, y),
                vertex(x + 16.0, y + 16.0),
                vertex(x, y + 16.0),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
        },
        transformation: Transformation::IDENTITY,
        clip_bounds: Rectangle {
            x,
            y,
            width: 16.0,
            height: 16.0,
        },
    }
}

fn frame(renderer: &mut Renderer, mesh: Mesh) -> Vec<u8> {
    renderer.reset(Rectangle::with_size(Size::new(64.0, 64.0)));
    renderer.draw_mesh(mesh);
    Headless::screenshot(renderer, SIZE, 1.0, Color::BLACK)
}

fn is_lit(frame: &[u8], x: u32, y: u32) -> bool {
    frame[((y * SIZE.width + x) * 4) as usize] > 128
}

#[test]
fn a_moved_mesh_leaves_nothing_behind() {
    let Some(mut renderer) = futures::executor::block_on(<Renderer as Headless>::new(
        renderer::Settings::default(),
        None,
    )) else {
        eprintln!("no graphics adapter: nothing to check");
        return;
    };

    let first = frame(&mut renderer, square(8.0, 8.0));
    assert!(is_lit(&first, 16, 16), "the first square is drawn");

    let second = frame(&mut renderer, square(40.0, 40.0));
    assert!(is_lit(&second, 48, 48), "the second square is drawn");
    assert!(!is_lit(&second, 16, 16), "the first square is still there");
}
