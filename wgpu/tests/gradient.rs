//! A gradient keeps its colors and offsets as 16-bit floats, which the shaders unpack on their own.
use iced_wgpu::Renderer;
use iced_wgpu::core::gradient::{Gradient, Linear};
use iced_wgpu::core::renderer::{self, Headless, Quad, Renderer as _};
use iced_wgpu::core::{Color, Point, Rectangle, Size, Transformation};
use iced_wgpu::graphics::gradient;
use iced_wgpu::graphics::mesh::{GradientVertex2D, Indexed, Mesh, Renderer as _};

const SIZE: Size = Size::new(256.0, 16.0);
const STOPS: [(f32, Color); 3] = [
    (0.0, Color::from_rgb(1.0, 0.5, 0.0)),
    (0.25, Color::from_rgb(0.1, 0.2, 0.9)),
    (1.0, Color::from_rgb(0.0, 1.0, 0.3)),
];

fn check(name: &str, draw: impl FnOnce(&mut Renderer)) {
    let Some(mut renderer) = futures::executor::block_on(<Renderer as Headless>::new(
        renderer::Settings::default(),
        None,
    )) else {
        eprintln!("no graphics adapter: nothing to check");
        return;
    };

    renderer.reset(Rectangle::with_size(SIZE));
    draw(&mut renderer);

    let frame = Headless::screenshot(&mut renderer, Size::new(256, 16), 1.0, Color::BLACK);
    if let Some(path) = std::env::var_os("DUMP") {
        std::fs::write(format!("{}-{name}", path.display()), &frame).unwrap();
    }

    for (x, color) in [(1, STOPS[0].1), (64, STOPS[1].1), (254, STOPS[2].1)] {
        let at = (8 * 256 + x) * 4;
        let expected = color.into_rgba8();

        for channel in 0..3 {
            let (drawn, expected) = (frame[at + channel], expected[channel]);
            assert!(
                drawn.abs_diff(expected) <= 8,
                "{name}, x {x}, channel {channel}: {drawn}, not {expected}"
            );
        }
    }
}

#[test]
fn a_quad_shows_the_colors_of_its_gradient() {
    check("quad", |renderer| {
        let linear = STOPS.iter().fold(
            Linear::new(std::f32::consts::FRAC_PI_2),
            |linear, (offset, color)| linear.add_stop(*offset, *color),
        );

        renderer.fill_quad(
            Quad {
                bounds: Rectangle::with_size(SIZE),
                ..Quad::default()
            },
            Gradient::Linear(linear),
        );
    });
}

#[test]
fn a_mesh_shows_the_colors_of_its_gradient() {
    check("mesh", |renderer| {
        let linear = STOPS.iter().fold(
            gradient::Linear::new(Point::ORIGIN, Point::new(SIZE.width, 0.0)),
            |linear, (offset, color)| linear.add_stop(*offset, *color),
        );
        let vertex = |x, y| GradientVertex2D {
            position: [x, y],
            gradient: linear.pack(),
        };

        renderer.draw_mesh(Mesh::Gradient {
            buffers: Indexed {
                vertices: vec![
                    vertex(0.0, 0.0),
                    vertex(SIZE.width, 0.0),
                    vertex(SIZE.width, SIZE.height),
                    vertex(0.0, SIZE.height),
                ],
                indices: vec![0, 1, 2, 0, 2, 3],
            },
            transformation: Transformation::IDENTITY,
            clip_bounds: Rectangle::with_size(SIZE),
        });
    });
}
