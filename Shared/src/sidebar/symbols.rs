//! Calculation marks share the same pen, x-height and superscript. Keep
//! their baselines independent of the document and system math fonts.
use super::Pen;
type Point = (f32, f32);
impl Pen<'_> {
    fn curve(&self, start: Point, segments: &[[Point; 3]]) {
        let mut points = vec![start];
        let mut a = start;
        for &[b, c, d] in segments {
            for i in 1..=10 {
                let t = i as f32 / 10.;
                let s = 1. - t;
                let at = |a: f32, b: f32, c: f32, d: f32| {
                    s * s * s * a + 3. * s * s * t * b + 3. * s * t * t * c + t * t * t * d
                };
                points.push((at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1)));
            }
            a = d;
        }
        self.path(&points);
    }
    pub(super) fn name(&self) {
        // The named operand sits left of the two equal-length bars.
        self.curve(
            (-10., -4.),
            &[
                [(-9., -7.), (-2., -7.), (-2., -2.)],
                [(-2., 1.), (-2., 3.), (-2., 6.)],
            ],
        );
        self.curve(
            (-2., -1.),
            &[
                [(-6., -1.), (-10., -1.), (-10., 3.)],
                [(-10., 7.), (-4., 7.), (-2., 3.)],
            ],
        );
        for y in [-3., 3.] {
            self.line(2., y, 11., y);
        }
    }
    pub(super) fn sum(&self) {
        self.path(&[
            (8., -4.),
            (8., -8.),
            (-8., -8.),
            (-1., 0.),
            (-8., 8.),
            (8., 8.),
            (8., 4.),
        ]);
    }
    pub(super) fn total(&self) {
        self.line(0., -11., 0., -5.);
        self.dot(0., -1.5);
        for y in [2.5, 6.5] {
            self.line(-10., y, 10., y);
        }
    }
    fn cross(&self, x: f32, y: f32) {
        self.line(x - 4.5, y - 5.5, x + 4.5, y + 5.5);
        self.line(x + 4.5, y - 5.5, x - 4.5, y + 5.5);
    }
    pub(super) fn function(&self) {
        self.curve(
            (-10., 9.),
            &[
                [(-7., 10.), (-6., 8.), (-5.5, 5.)],
                [(-5., 2.), (-4.5, -2.), (-4., -5.)],
                [(-3.5, -8.), (-2., -10.), (1., -9.)],
            ],
        );
        self.line(-9., -2., 0., -2.);
        self.cross(6., 1.);
    }
    fn square(&self) {
        self.curve(
            (4.5, -6.),
            &[
                [(4.5, -10.), (10.5, -10.), (10.5, -7.)],
                [(10.5, -5.), (7.5, -4.), (4.5, -0.5)],
            ],
        );
        self.line(4., -0.5, 11., -0.5);
    }
    pub(super) fn power(&self) {
        self.cross(-5.5, 3.);
        self.square();
    }
    pub(super) fn unit(&self) {
        self.line(-11., -3., -11., 7.);
        for x in [-11., -5.] {
            self.curve((x, 0.), &[[(x, -4.), (x + 6., -5.), (x + 6., 0.)]]);
            self.line(x + 6., 0., x + 6., 7.);
        }
        self.square();
    }
    pub(super) fn currency(&self) {
        self.curve(
            (6., -4.),
            &[
                [(6., -9.), (-6., -9.), (-6., -4.)],
                [(-6., 1.), (6., -1.), (6., 4.)],
                [(6., 9.), (-6., 9.), (-6., 4.)],
            ],
        );
        self.line(0., -10., 0., 10.);
    }
    pub(super) fn convert(&self) {
        for d in [-1., 1.] {
            self.line(-11. * d, -4. * d, 10. * d, -4. * d);
            self.path(&[(6. * d, -8. * d), (10. * d, -4. * d), (6. * d, 0.)]);
        }
    }
    pub(super) fn column_names(&self) {
        for x in [-6., 6.] {
            self.line(x - 4.5, -7., x + 4.5, -7.);
            self.frame(x - 5., -3., x + 5., 9.);
        }
    }
}
