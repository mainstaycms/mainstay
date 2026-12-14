//! The geometry of an image's copies: the sizes a field declares, the region each is cut from, what
//! it measures and what it is named. Pure: nothing here reads or writes.

use crate::content::content_type::ContentType;
use crate::content::field::FieldKind;

/// The narrowest a half or a quarter of a size is made.
const NARROWEST_FRACTION: u32 = 150;
const FRACTIONS: [(&str, u32); 2] = [("0.5", 2), ("0.25", 4)];
/// Kept out of a size's name, where it names a fraction.
pub const FRACTION_MARK: char = '@';

/// A width alone scales; with a height the image is cut to the shape first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: Option<u32>,
}

/// The part of an upright original a copy is made from.
#[derive(Debug, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Avif,
    Webp,
}

impl Format {
    pub const ALL: [Self; 2] = [Self::Avif, Self::Webp];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Avif => "avif",
            Self::Webp => "webp",
        }
    }

    pub fn media_type(self) -> &'static str {
        match self {
            Self::Avif => "image/avif",
            Self::Webp => "image/webp",
        }
    }
}

impl Size {
    /// `[width]` or `[width, height]`, as a field declares it and a declaration is checked to be.
    pub fn declared_as(dimensions: &[u32]) -> Self {
        Self {
            width: dimensions[0],
            height: dimensions.get(1).copied(),
        }
    }

    /// Where an original of `original` pixels with this focal point, in percentages, is cut.
    pub fn region(self, original: (u32, u32), focal: (u32, u32)) -> Region {
        let (width, height) = original;
        let Some(shape_height) = self.height else {
            return Region {
                x: 0,
                y: 0,
                width,
                height,
            };
        };
        let is_wider = u64::from(width) * u64::from(shape_height) > u64::from(height) * u64::from(self.width);
        let (cut_width, cut_height) = if is_wider {
            (scaled(height, self.width, shape_height).min(width), height)
        } else {
            (width, scaled(width, shape_height, self.width).min(height))
        };

        Region {
            x: offset(width, cut_width, focal.0),
            y: offset(height, cut_height, focal.1),
            width: cut_width,
            height: cut_height,
        }
    }

    /// What a copy cut from the region measures: nothing is enlarged.
    pub fn output(self, region: &Region) -> (u32, u32) {
        let fits = region.width <= self.width && self.height.is_none_or(|height| region.height <= height);

        match self.height {
            _ if fits => (region.width, region.height),
            Some(height) => (self.width, height),
            None => (self.width, scaled(region.height, self.width, region.width)),
        }
    }

    pub fn copy_name(self, hash: &str, focal: (u32, u32), format: Format) -> String {
        let extension = format.extension();

        match self.height {
            Some(height) => format!("{hash}-{}x{height}-{}-{}.{extension}", self.width, focal.0, focal.1),
            None => format!("{hash}-{}.{extension}", self.width),
        }
    }
}

/// `length * numerator / denominator`, rounded half away from zero and at least 1.
fn scaled(length: u32, numerator: u32, denominator: u32) -> u32 {
    let product = u128::from(length) * u128::from(numerator);
    let rounded = (2 * product + u128::from(denominator)) / (2 * u128::from(denominator));

    u32::try_from(rounded).unwrap_or(u32::MAX).max(1)
}

/// Where a cut starts: as near centred on the focal percentage as the edges allow.
fn offset(length: u32, cut: u32, percentage: u32) -> u32 {
    // A negative start is clamped to 0, so it need not be rounded as one.
    let hundredths = (u64::from(length) * u64::from(percentage)).saturating_sub(50 * u64::from(cut));
    let start = u32::try_from((hundredths + 50) / 100).unwrap_or(u32::MAX);

    start.min(length - cut)
}

/// A size and its half and quarter, by the name a payload gives each.
pub fn with_fractions(name: &str, dimensions: &[u32]) -> Vec<(String, Size)> {
    let size = Size::declared_as(dimensions);
    let mut sizes = vec![(name.to_owned(), size)];

    for (fraction, divisor) in FRACTIONS {
        let width = size.width / divisor;

        if width < NARROWEST_FRACTION {
            break;
        }

        let height = size.height.map(|height| (height / divisor).max(1));
        sizes.push((format!("{name}{FRACTION_MARK}{fraction}"), Size { width, height }));
    }

    sizes
}

/// Every size any image field of any type declares, fractions included, each once: what every image
/// is copied at.
pub fn declared(types: &[ContentType]) -> Vec<Size> {
    let mut sizes = Vec::new();

    for field in types.iter().flat_map(ContentType::all_fields) {
        let FieldKind::Image(declared) = field.kind else {
            continue;
        };

        for (name, dimensions) in declared {
            for (_, size) in with_fractions(name, dimensions) {
                if !sizes.contains(&size) {
                    sizes.push(size);
                }
            }
        }
    }

    sizes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(dimensions: &[u32], original: (u32, u32), focal: (u32, u32)) -> (Region, (u32, u32)) {
        let size = Size::declared_as(dimensions);
        let region = size.region(original, focal);
        let output = size.output(&region);

        (region, output)
    }

    #[test]
    fn a_crop_is_the_largest_of_its_shape_around_the_focal_point_and_enlarges_nothing() {
        let region = |x, y, width, height| Region { x, y, width, height };

        assert_eq!(
            cut(&[120, 120], (320, 160), (0, 50)),
            (region(0, 0, 160, 160), (120, 120))
        );
        assert_eq!(
            cut(&[120, 120], (320, 160), (100, 50)),
            (region(160, 0, 160, 160), (120, 120))
        );
        // 320 by 400/1200 is 106.67, which rounds up.
        assert_eq!(
            cut(&[1200, 400], (320, 160), (0, 50)),
            (region(0, 27, 320, 107), (320, 107))
        );
        assert_eq!(cut(&[300], (320, 160), (0, 50)), (region(0, 0, 320, 160), (300, 150)));
        assert_eq!(cut(&[300], (200, 300), (50, 50)), (region(0, 0, 200, 300), (200, 300)));
        assert_eq!(cut(&[1, 1000], (5000, 2), (50, 50)).0.width, 1);
    }

    #[test]
    fn a_half_and_a_quarter_are_made_down_to_150_wide() {
        let names = |dimensions: &[u32]| {
            with_fractions("s", dimensions)
                .into_iter()
                .map(|(name, size)| (name, size.width, size.height))
                .collect::<Vec<_>>()
        };

        assert_eq!(names(&[299]), [("s".to_owned(), 299, None)]);
        assert_eq!(
            names(&[600, 1]),
            [
                ("s".to_owned(), 600, Some(1)),
                ("s@0.5".to_owned(), 300, Some(1)),
                ("s@0.25".to_owned(), 150, Some(1)),
            ]
        );
    }

    #[test]
    fn a_copy_is_named_by_everything_it_is_made_of() {
        let name = |dimensions: &[u32], format| Size::declared_as(dimensions).copy_name("h", (0, 50), format);

        assert_eq!(name(&[300], Format::Avif), "h-300.avif");
        assert_eq!(name(&[160, 90], Format::Webp), "h-160x90-0-50.webp");
    }
}
