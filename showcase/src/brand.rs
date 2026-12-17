use fframes::{Svgr, animation::Easing, svgr};

pub const SPRING_SNAPPY: Easing = Easing::Spring {
    mass: 1.0,
    stiffness: 260.0,
    damping: 26.0,
};

pub const SPRING_CALM: Easing = Easing::Spring {
    mass: 1.0,
    stiffness: 170.0,
    damping: 24.0,
};

/// Vector Shiv dagger mark placed cleanly at `(x, y)` scaled by `scale`.
pub fn shiv_mark(x: f32, y: f32, scale: f32) -> Svgr<'static> {
    let tf = format!("translate({x:.2}, {y:.2}) scale({scale:.3}) rotate(40 60 60)");
    svgr!(
        <g transform={tf}>
            <polygon points="58,4 70,40 67,64 51,64 50,30" fill="#EDE6D6" />
            <polygon points="58,4 59,64 51,64 50,30" fill="#BFB7A4" />
            <rect x="50" y="69" width="20" height="10" rx="2" fill="#C9A44C" />
            <rect x="50" y="83" width="20" height="10" rx="2" fill="#C9A44C" />
            <rect x="50" y="97" width="20" height="18" rx="3" fill="#C9A44C" />
        </g>
    )
}

/// Full vector `SHIV` wordmark centered on `cx, cy` at target pixel `width`.
pub fn shiv_wordmark(cx: f32, cy: f32, width: f32) -> Svgr<'static> {
    let s = width / 2339.0;
    let h = 1043.0 * s;
    let x0 = cx - width * 0.5;
    let y0 = cy - h * 0.5;
    let outer_tf = format!("translate({x0:.2}, {y0:.2}) scale({s:.6})");
    svgr!(
        <g transform={outer_tf}>
            <g fill="#EDE6D6">
                <path d="M0 763.5V663.5H134V722.5L167 755.5H374L408 721.5V605.5L375 572.5H110L2 464.5V279.5L110 171.5H426L534 279.5V380.5H400V320.5L367 287.5H169L136 320.5V423.5L169 456.5H434L542 564.5V761.5L432 871.5H108Z" />
                <path d="M672 171.5H808V464.5H1104V171.5H1240V871.5H1104V580.5H808V871.5H672Z" />
                <path d="M1708.3 171.5H1848.3L2022.3 709.5H2024.3L2198.3 171.5H2338.3L2089.3 871.5H1957.3Z" />
            </g>
            <g transform="translate(1312.0 0) scale(10.430)">
                <polygon points="15,0 24,34 22,60 8,60 7,26" fill="#EDE6D6" />
                <polygon points="15,0 15,60 8,60 7,26" fill="#BFB7A4" />
                <rect x="7" y="64" width="16" height="4" rx="1.5" fill="#C9A44C" />
                <rect x="7" y="74" width="16" height="6" rx="1.5" fill="#C9A44C" />
                <rect x="7" y="86" width="16" height="14" rx="2" fill="#C9A44C" />
            </g>
        </g>
    )
}
