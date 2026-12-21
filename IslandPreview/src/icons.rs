use rune::Icon;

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
outline!(
    OPEN_MEDIA,
    "M6 5.4Q6 3.65 7.52 4.55L19.2 11.15Q20.65 12 19.2 12.85L7.52 19.45Q6 20.35 6 18.6Z"
);
outline!(REPLAY, "M13.8 1.8 10 5l3.8 3.2M10 5h2.8a8 8 0 1 1-7.2 4.5");
outline!(LIST, "M3 5.5h18M3 12h8.5M3 18.5h8.5M16 11l5 3.8-5 3.8Z");
pub static QUEUE: Icon = Icon {
    name: "queue",
    view: 24.,
    body: r#"<path fill="currentColor" d="M2 8.2Q2 6.9 3.1 7.6L9 11.3Q10 12 9 12.7L3.1 16.4Q2 17.1 2 15.8Z"/><path fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" d="M12 5.5h9.5M12 12h9.5M12 18.5h9.5"/>"#,
};
outline!(
    SUB,
    "M5 4.5h14q3 0 3 3v9q0 3-3 3H5q-3 0-3-3v-9q0-3 3-3ZM6 11h6m3.5 0H18M6 15h2.5m3.5 0h6"
);
outline!(CHECK, "M4.5 12.5l5 5L20 7");
outline!(
    LYRICS,
    "M6 3.5h12q3 0 3 3v8q0 3-3 3h-5.5L7 21v-3.5H6q-3 0-3-3v-8q0-3 3-3ZM7.5 8.5h9M7.5 12.5h5.7"
);
outline!(CHEVRON_UP, "M5 15.5l7-7 7 7");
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
outline!(
    APPEARANCE,
    "M12 2.75a9.25 9.25 0 1 0 0 18.5h1.25a2.4 2.4 0 0 0 2-3.73A2.25 2.25 0 0 1 17.13 14h1.12c1.8 0 3-1.3 3-3C21.25 6.36 16.89 2.75 12 2.75ZM7 12h.5M9.25 7.8h.5M14.3 7.5h.5M17.6 10.25h.5"
);
outline!(
    EQUALIZER,
    "M3 7h3M12 7h9M3 17h9M18 17h3M12 7a3 3 0 1 1-6 0 3 3 0 1 1 6 0M18 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0"
);
outline!(
    SETTINGS,
    "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2ZM12 15a3 3 0 1 0 0-6a3 3 0 0 0 0 6Z"
);
outline!(
    MUSIC,
    "M9 17V6l12-3v12M9 10l12-3M9 17a3 2.5 0 1 1-6 0 3 2.5 0 1 1 6 0ZM21 15a3 2.5 0 1 1-6 0 3 2.5 0 1 1 6 0Z"
);
outline!(
    FILM,
    "M5 5h14q2 0 2 2v10q0 2-2 2H5q-2 0-2-2V7q0-2 2-2ZM10 9l5 3-5 3Z"
);
outline!(
    HISTORY,
    "M3.5 10a8.7 8.7 0 1 1 1.6 7.3M3.5 5.5V10H8M12 7.3v5l3.3 2"
);
outline!(
    LINK_FOLDER,
    "M3 7q0-2 2-2h4l2.3 2H19q2 0 2 2v8q0 2-2 2H5q-2 0-2-2ZM12 10.2v5.6M9.2 13h5.6"
);
outline!(PLUS, "M12 5v14M5 12h14");
outline!(CHEVRON_DOWN, "M6 9l6 6 6-6");
outline!(
    REFRESH,
    "M20 11a8 8 0 0 0-14.5-4.6M4 4v4.5h4.5M4 13a8 8 0 0 0 14.5 4.6M20 20v-4.5h-4.5"
);
outline!(
    SEARCH,
    "M10.8 4.5a6.3 6.3 0 1 0 0 12.6a6.3 6.3 0 1 0 0-12.6ZM15.5 15.5l4.2 4.2"
);
outline!(
    GLOBE,
    "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18ZM3.3 12h17.4M12 3c2.5 2.7 3.8 5.7 3.8 9s-1.3 6.3-3.8 9M12 3c-2.5 2.7-3.8 5.7-3.8 9s1.3 6.3 3.8 9"
);
outline!(
    FILE_PLUS,
    "M14 3H7q-2 0-2 2v14q0 2 2 2h10q2 0 2-2V8ZM14 3v5h5M12 11.5v5M9.5 14h5"
);
outline!(
    EDIT,
    "M4 20h4.2L19 9.2a1.6 1.6 0 0 0 0-2.3l-1.9-1.9a1.6 1.6 0 0 0-2.3 0L4 15.8ZM13.5 6.5l4 4"
);
pub static PIP: Icon = Icon {
    name: "pip",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" d="M8.5 18H5q-3 0-3-3V7q0-3 3-3h13q3 0 3 3v1"/><rect x="11" y="10.5" width="11.5" height="9" rx="1.9" fill="currentColor"/>"#,
};
outline!(
    PIP_EXIT,
    "M21 17.5q0 2-2 2H5q-2 0-2-2v-11q0-2 2-2h6.5M14.5 9.5L20 4M20 9V4h-5"
);
outline!(
    ROTATE,
    "M20 12a8 8 0 1 1-2.3-5.6L20 8.5M20 4v4.5h-4.5"
);
outline!(
    AB_LOOP,
    "M4 12a5.5 5.5 0 0 1 5.5-5.5h5a5.5 5.5 0 0 1 0 11h-5A5.5 5.5 0 0 1 4 12ZM8.5 14.5l1.5-5 1.5 5M9.1 13h1.8M14 9.5v5h1.6a1.3 1.3 0 0 0 0-2.6H14m0 0h1.4a1.2 1.2 0 0 0 0-2.4H14"
);
outline!(
    INFO,
    "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18ZM12 11v5M12 7.8h.01"
);
