use rune::Icon;

pub static PRISM: Icon = Icon::svg("ktp-prism", include_str!("../assets/home.svg"));

macro_rules! outline {
    ($name:ident, $d:literal) => {
        pub static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.,
            body: concat!(r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d=""#, $d, r#""/>"#),
        };
    };
}
pub static MARK: Icon = Icon {
    name: "ktp",
    view: 28.,
    body: r#"<rect x="2.5" y="7" width="23" height="14" rx="7" fill="none" stroke="currentColor" stroke-opacity="0.26" stroke-width="2.1"/><path fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" d="M14 7h4.5a7 7 0 0 1 0 14h-9A7 7 0 0 1 2.5 14"/><path fill="currentColor" d="M12.2 11.1c0-.7.75-1.1 1.35-.75l4.4 2.65c.6.35.6 1.25 0 1.6l-4.4 2.65c-.6.35-1.35-.05-1.35-.75Z"/>"#,
};
pub static PLAY: Icon = Icon {
    name: "play",
    view: 24.,
    body: r#"<path fill="currentColor" d="M5.7 4a1.85 1.85 0 0 1 2.8-1.6l12.1 7.97a1.92 1.92 0 0 1 0 3.26L8.5 21.6A1.85 1.85 0 0 1 5.7 20Z"/>"#,
};
pub static PAUSE: Icon = Icon {
    name: "pause",
    view: 24.,
    body: r#"<path fill="currentColor" d="M5 4.7Q5 3 6.7 3H9q1.5 0 1.5 1.7v14.6Q10.5 21 9 21H6.7Q5 21 5 19.3Zm8.5 0Q13.5 3 15 3h2.3Q19 3 19 4.7v14.6Q19 21 17.3 21H15q-1.5 0-1.5-1.7Z"/>"#,
};
outline!(
    BACK,
    "M9 2 6 5l3 3M6 5a9.1 9.1 0 1 1-3 6M8 11l1.8-1v6.2M14.3 10c-2.65 0-2.65 6.2 0 6.2s2.65-6.2 0-6.2Z"
);
outline!(
    NEXT,
    "M15 2l3 3-3 3M18 5a9.1 9.1 0 1 0 3 6M8 11l1.8-1v6.2M14.3 10c-2.65 0-2.65 6.2 0 6.2s2.65-6.2 0-6.2Z"
);
outline!(
    VOL,
    "M3 9v6h4l5 4V5L7 9H3Zm12.7-.5a5.4 5.4 0 0 1 0 7M18.4 5.3a9.4 9.4 0 0 1 0 13.4"
);
outline!(MUTE, "M3 9v6h4l5 4V5L7 9H3Zm13.5.6 5 5m0-5-5 5");
outline!(LIST, "M3 5.5h18M3 12h8.5M3 18.5h8.5M16 11l5 3.8-5 3.8Z");
outline!(
    SUB,
    "M5 4.5h14q3 0 3 3v9q0 3-3 3H5q-3 0-3-3v-9q0-3 3-3ZM5.7 11h5m3 0h4.5M5.7 15H8m3 0h7.2"
);
outline!(FULL, "M3.5 9V4h5m7 0h5v5m0 6v5h-5m-7 0h-5v-5");
outline!(EXIT, "M8.5 4v5h-5m17 0h-5V4m0 16v-5h5m-17 0h5v5");
outline!(CHECK, "M4.5 12.5l5 5L20 7");
outline!(DOWN, "M5 9l7 7 7-7");
outline!(RETURN, "M11 5 4 12l7 7M4 12h16");
outline!(
    KEYBOARD,
    "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.15M10 9h.15M14 9h.15M18 9h.15M6 12.2h.15M10 12.2h.15M14 12.2h.15M18 12.2h.15M8 15.5h8"
);
outline!(CLOSE, "M4 4l16 16M20 4 4 20");
outline!(MIN, "M3 12h18");
outline!(MAX, "M5 4h14q1 0 1 1v14q0 1-1 1H5q-1 0-1-1V5Q4 4 5 4Z");
outline!(RESTORE, "M7 4V2h15v15h-2M3 7h14v14H3Z");
outline!(
    FOLDER,
    "M3 18V5a1 1 0 0 1 1-1h5l2 2h8q1 0 1 1v2M3 19l2-9h17l-2 9Z"
);
