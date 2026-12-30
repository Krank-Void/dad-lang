use dad_lang::gui::canvas::{Canvas, Color};

#[test]
fn rounded_rect_fills_inside_and_leaves_corners_empty() {
    let mut c = Canvas::new(100, 100);
    c.clear(Color::rgba(0, 0, 0, 0));
    c.rounded_rect(10.0, 10.0, 80.0, 80.0, 20.0, Color::rgba(255, 0, 0, 255), Color::rgba(255, 0, 0, 255));
    let at = |x: usize, y: usize| c.pixels[(y * 100 + x) * 4 + 3];
    assert_eq!(at(50, 50), 255, "المنتصف يجب أن يكون معتماً");
    assert_eq!(at(11, 11), 0, "الزاوية يجب أن تبقى فارغة");
    assert_eq!(at(50, 12), 255, "منتصف الحافة العليا يجب أن يكون معتماً");
}

#[test]
fn gradient_changes_vertically() {
    let mut c = Canvas::new(10, 10);
    c.rounded_rect(0.0, 0.0, 10.0, 10.0, 0.0, Color::rgba(0, 0, 0, 255), Color::rgba(255, 255, 255, 255));
    let top = c.pixels[(0 * 10 + 5) * 4];
    let bottom = c.pixels[(9 * 10 + 5) * 4];
    assert!(bottom > top, "التدرج يجب أن يفتح للأسفل");
}

#[test]
fn png_encoding_produces_valid_header() {
    let mut c = Canvas::new(4, 4);
    c.clear(Color::rgba(10, 20, 30, 255));
    let bytes = dad_lang::gui::png::encode(&c);
    assert_eq!(&bytes[0..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    assert!(bytes.windows(4).any(|w| w == b"IHDR"));
    assert!(bytes.windows(4).any(|w| w == b"IEND"));
}
