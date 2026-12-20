//! The layout tokens of Q-100 (docs/tasks/T4.md, done-when 15).

use gvade_core::tokens;

#[test]
fn window_minimum_and_design_sizes() {
    assert_eq!(
        (tokens::VENTANA_MINIMA_ANCHO, tokens::VENTANA_MINIMA_ALTO),
        (960.0, 600.0)
    );
    assert_eq!(
        (tokens::VENTANA_DISENO_ANCHO, tokens::VENTANA_DISENO_ALTO),
        (1280.0, 800.0)
    );
}

#[test]
fn pane_widths_and_fold_breakpoint() {
    assert_eq!(tokens::BARRA_LATERAL_ANCHO, 220.0);
    assert_eq!(tokens::BARRA_LATERAL_CORTE_ANCHO, 1280.0);
    assert_eq!(tokens::ARBOL_ANCHO, 280.0);
    assert_eq!(tokens::ARBOL_MINIMO_ANCHO, 200.0);
    assert_eq!(tokens::ARBOL_MAXIMO_ANCHO, 480.0);
}
