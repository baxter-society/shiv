use super::*;

#[test]
fn donation_urls_need_https_and_a_known_host() {
    assert!(is_donation_url("https://ko-fi.com/lilotty"));
    assert!(is_donation_url("https://www.patreon.com/x"));
    assert!(is_donation_url("https://PayPal.me/x"));
    assert!(!is_donation_url("http://ko-fi.com/x"));
    assert!(!is_donation_url("https://evil.test/ko-fi.com"));
    assert!(!is_donation_url("https://ko-fi.com@evil.test/x"));
    assert!(!is_donation_url("https://ko-fi.com.evil.test/x"));
    assert!(!is_donation_url("https://ko-fi.com:444/x"));
    assert!(!is_donation_url("https://ko-fi.com/x\nbar"));
    assert!(!is_donation_url("https://ko-fi.com/x y"));
    assert!(!is_donation_url("javascript:alert(1)"));
    assert!(!is_donation_url(""));
}

#[test]
fn a_mod_offers_its_first_safe_donation_link() {
    let m: ModDto = serde_json::from_str(
        r#"{"id":"a","remoteId":"1","name":"n","modAuthorId":"auth",
        "metadata":{"donationLinks":[{"url":"https://evil.test/x","platform":"Ko-fi"},
        {"platform":"Patreon"},{"url":"https://ko-fi.com/me","platform":"Ko-fi"}]}}"#,
    )
    .unwrap();
    assert_eq!(m.donation_link(), Some(("Ko-fi", "https://ko-fi.com/me")));
    assert_eq!(m.mod_author_id.as_deref(), Some("auth"));
    let none: ModDto = serde_json::from_str(
        r#"{"id":"a","remoteId":"1","name":"n","metadata":{"donationLinks":null}}"#,
    )
    .unwrap();
    assert_eq!(none.donation_link(), None);
}

#[test]
fn streaming_catalog_rows_skips_malformed_entries_without_failing() {
    let rows: CatalogRows = serde_json::from_str(
        r#"[
            {"id":"ok","remoteId":"1","name":"Good","likes":5,"unknown":{"nested":[1,2]}},
            {"id":"missing-name","remoteId":"2"},
            {"id":"null-likes","remoteId":"3","name":"Bad","likes":null},
            42,
            null,
            {"id":"ok2","remoteId":"4","name":"Good 2","tags":["a","b"]}
        ]"#,
    )
    .unwrap();
    assert_eq!(rows.0.len(), 2);
    assert_eq!(rows.0[0].id, "ok");
    assert_eq!(rows.0[1].id, "ok2");
}

#[test]
fn shrink_to_fit_trims_spare_capacity_without_altering_values() {
    let mut s = String::with_capacity(256);
    s.push_str("abc");
    let mut dto = ModDto {
        id: s.clone(),
        remote_id: "1".into(),
        name: "Mod".into(),
        description: Some(s.clone()),
        metadata: Some(Box::new(ModMetadata {
            donation_links: Some({
                let mut v = Vec::with_capacity(8);
                let mut url = String::with_capacity(128);
                url.push_str("https://ko-fi.com/x");
                v.push(DonationLink {
                    url: Some(url),
                    platform: Some(String::with_capacity(32)),
                });
                v
            }),
        })),
        ..ModDto::default()
    };
    dto.shrink_to_fit();
    assert_eq!(dto.id, "abc");
    assert_eq!(dto.id.capacity(), dto.id.len());
    assert_eq!(dto.description.as_ref().unwrap().capacity(), 3);
    let links = dto
        .metadata
        .as_ref()
        .unwrap()
        .donation_links
        .as_ref()
        .unwrap();
    assert_eq!(links.capacity(), links.len());
    assert_eq!(links[0].url.as_ref().unwrap().capacity(), 19);
}

#[test]
fn parse_catalog_reader_handles_chunk_boundaries_and_dedups_fields() {
    struct TinyReader<'a> {
        data: &'a [u8],
        pos: usize,
        step: usize,
    }
    impl io::Read for TinyReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = (self.data.len() - self.pos).min(self.step).min(buf.len());
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    let empty = parse_catalog_reader(io::Cursor::new(b"  [] \n"), 4).unwrap();
    assert!(empty.is_empty());

    let payload = br#"[
        {"id":"a","remoteId":"1","name":"One","description":"Line \\\"quoted\\\" \\\\ end","images":["https://cdn.example/1.webp"],"thumbnailUrl":"https://cdn.example/1.webp","metadata":{"donationLinks":[{"url":"https://evil.test/x"}]}},
        {"id":"bad","name":"MissingRemote"},
        {"id":"b","remoteId":"2","name":"Two","metadata":{}}
    ]"#;
    let mods = parse_catalog_reader(
        TinyReader {
            data: payload,
            pos: 0,
            step: 7,
        },
        2,
    )
    .unwrap();
    assert_eq!(mods.len(), 2);
    assert_eq!(mods[0].thumbnail_url, None);
    assert_eq!(
        mods[0].effective_thumbnail_url(),
        Some("https://cdn.example/1.webp")
    );
    assert!(mods[0].metadata.is_none());
    assert!(mods[1].metadata.is_none());

    assert!(matches!(
        parse_catalog_reader(
            io::Cursor::new(br#"[{"id":"a","remoteId":"1","name":"A"},]"#),
            1
        ),
        Err(ApiError::Parse(_))
    ));
    assert!(matches!(
        parse_catalog_reader(io::Cursor::new(b"[] trailing"), 1),
        Err(ApiError::Parse(_))
    ));
    assert!(matches!(
        parse_catalog_reader(io::Cursor::new(br#"{"not":"an array"}"#), 1),
        Err(ApiError::Parse(_))
    ));
}

#[test]
fn streaming_catalog_round_trips_is_wip_and_detects_wip_urls() {
    let payload = br#"[
        {"id":"gb-wip-10","remoteId":"10","name":"Wip Flag","isWip":true},
        {"id":"mod_1","remoteId":"20","name":"Wip URL","remoteUrl":"https://GAMEBANANA.com/wips/20?foo=1"},
        {"id":"mod_2","remoteId":"30","name":"Sound","remoteUrl":"https://gamebanana.com/sounds/30","isAudio":true},
        {"id":"mod_3","remoteId":"40","name":"Not GB","remoteUrl":"https://evilgamebanana.com/wips/40"}
    ]"#;
    let mods = parse_catalog_reader(io::Cursor::new(payload), 4).unwrap();
    assert_eq!(mods.len(), 4);
    assert!(mods[0].is_wip);
    assert!(mods[0].is_wip_submission());
    assert_eq!(mods[0].submission_kind(), crate::SubmissionKind::Wip);

    assert!(!mods[1].is_wip);
    assert!(mods[1].is_wip_submission());
    assert_eq!(mods[1].submission_kind(), crate::SubmissionKind::Wip);

    assert!(!mods[2].is_wip_submission());
    assert_eq!(mods[2].submission_kind(), crate::SubmissionKind::Sound);

    assert!(!mods[3].is_wip_submission());
    assert_eq!(mods[3].submission_kind(), crate::SubmissionKind::Mod);

    let mut out = Vec::new();
    write_catalog_writer(&mut out, &mods).unwrap();
    let round_tripped = parse_catalog_reader(io::Cursor::new(out), 4).unwrap();
    assert_eq!(round_tripped, mods);

    for bad in [
        "https://evil@sub.gamebanana.com/wips/1",
        "https://evil.com@gamebanana.com/wips/1",
        "https://gamebanana.com:444/wips/1",
        "https://gamebanana.com\\@evil.com/wips/1",
        "https://gamebanana.com/wips/1 extra",
        "https://gamebanana.com/wips/1\nbar",
    ] {
        assert!(!is_gamebanana_wip_url(bad), "{bad} should be rejected");
    }
}
