//! WCAG 2.x contrast ratios between brand colours (docs/marca.md, "Contrast").
use crate::tokens::Rgba;

fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.039_28 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(c: Rgba) -> f64 {
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// The WCAG contrast ratio of two opaque colours, from 1.0 (equal) to 21.0 (black on white); alpha is ignored.
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (light, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{ACENTO_HONDO, ACENTO_VIVO, BLANCO, CLARO, OSCURO, Theme};

    const MIN: f64 = 4.5;

    #[test]
    fn ratio_matches_the_wcag_extremes() {
        // brand: allowed, WCAG black, the extreme the ratio is checked against
        let black = Rgba::new(0, 0, 0, 255);
        assert!((contrast_ratio(black, BLANCO) - 21.0).abs() < 1e-9);
        assert!((contrast_ratio(BLANCO, BLANCO) - 1.0).abs() < 1e-9);
        assert_eq!(contrast_ratio(black, BLANCO), contrast_ratio(BLANCO, black));
    }

    fn texts(theme: &Theme) -> Vec<(&'static str, Rgba)> {
        vec![
            ("tinta", theme.tinta),
            ("tinta-2", theme.tinta_2),
            ("texto-3", theme.texto_3),
            ("acento-texto", theme.acento_texto),
            ("estado.inactivo", theme.estado.inactivo),
            ("estado.trabajando", theme.estado.trabajando),
            ("estado.esperando", theme.estado.esperando),
            ("estado.fallido", theme.estado.fallido),
            ("estado.hecho", theme.estado.hecho),
            ("estado.cancelado", theme.estado.cancelado),
        ]
    }

    fn failures() -> Vec<String> {
        let mut failures = Vec::new();
        for (name, theme) in [("oscuro", &OSCURO), ("claro", &CLARO)] {
            let grounds = [
                ("fondo", theme.fondo),
                ("superficie", theme.superficie),
                ("superficie-2", theme.superficie_2),
            ];
            for (text_name, text) in texts(theme) {
                for (ground_name, ground) in grounds {
                    // docs/marca.md forbids the light accent text on the second surface.
                    if name == "claro"
                        && text_name == "acento-texto"
                        && ground_name == "superficie-2"
                    {
                        continue;
                    }
                    let ratio = contrast_ratio(text, ground);
                    if ratio < MIN {
                        failures.push(format!(
                            "{name}: {text_name} on {ground_name} is {ratio:.2}:1"
                        ));
                    }
                }
            }
        }
        let pairs = [
            ("claro tinta on acento.vivo", CLARO.tinta, ACENTO_VIVO),
            ("blanco on acento.hondo", BLANCO, ACENTO_HONDO),
        ];
        for (label, text, ground) in pairs {
            let ratio = contrast_ratio(text, ground);
            if ratio < MIN {
                failures.push(format!("{label} is {ratio:.2}:1"));
            }
        }
        failures
    }

    #[test]
    fn tokens_meet_the_text_contrast_the_sheet_claims() {
        let failures = failures();
        assert!(
            failures.is_empty(),
            "below {MIN}:1:\n{}",
            failures.join("\n")
        );
    }
}
