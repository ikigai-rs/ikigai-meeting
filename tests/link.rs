//! The plain-link backend, `urn:meeting:link:schedule` (ledger #4520), and the facade's
//! `provider=link`. Every kernel here is built with a transport and a secret reader that PANIC
//! if called, so a passing test is also proof that nothing was sent and nothing was read.

use async_trait::async_trait;
use ikigai_conformance::Suite;
use ikigai_core::{
    ArgRef, Capability, EndpointSpace, Error, FailureClass, Fallback, Iri, Kernel, Request, Verb,
};
use ikigai_http::{HttpRequest, HttpResponse, HttpTransport};
use ikigai_meeting::{
    link_space, SecretReader, ZoomConfig, CAP_NET, CAP_SECRET_READ, FACES, LINK_EVENT_PREFIX,
    LINK_NOT_STORED, LINK_SCHEDULE, NOT_FOR_A_LINK,
};
use oxrdf::Term;
use std::sync::Arc;

/// A meeting link that carries its own passcode: no refusal may repeat it.
const LINK: &str = "https://meet.example.org/j/123456789?pwd=PASSCODE-9f31";
const FACADE: &str = "urn:meeting:schedule";
const ZOOM: &str = "urn:meeting:zoom:schedule";
const ICAL: &str = "http://www.w3.org/2002/12/cal/ical#";

struct PanicTransport;

#[async_trait]
impl HttpTransport for PanicTransport {
    async fn send(&self, _: HttpRequest) -> Result<HttpResponse, String> {
        panic!("the plain-link path sent a request");
    }
}

struct PanicSecrets;

impl SecretReader for PanicSecrets {
    fn read(&self, name: &str) -> ikigai_core::Result<Vec<u8>> {
        panic!("the plain-link path read the secret {name}");
    }
}

/// The module as a host binds it: Zoom's space (with the panicking transport and keystore) and
/// the plain-link space.
fn kernel() -> Kernel {
    let zoom: Arc<EndpointSpace> = Arc::new(ikigai_meeting::space(
        Arc::new(PanicTransport),
        Arc::new(PanicSecrets),
        ZoomConfig::default(),
    ));
    let link: Arc<EndpointSpace> = Arc::new(link_space());
    Kernel::new(Arc::new(Fallback::new(vec![zoom, link])))
}

fn request(verb: Verb, iri: &str, args: &[(&str, &str)]) -> Request {
    let mut request = Request::new(verb, Iri::parse(iri).unwrap());
    for (name, value) in args {
        request = request.with_arg(*name, ArgRef::Inline(value.as_bytes().to_vec()));
    }
    request
}

fn issue_as(iri: &str, args: &[(&str, &str)], cap: &Capability) -> Result<(String, String), Error> {
    futures::executor::block_on(kernel().issue(request(Verb::Sink, iri, args), cap))
        .map(|r| (r.repr_type.to_string(), String::from_utf8(r.bytes).unwrap()))
}

fn issue(iri: &str, args: &[(&str, &str)]) -> Result<(String, String), Error> {
    issue_as(iri, args, &Capability::root())
}

fn base() -> Vec<(&'static str, &'static str)> {
    vec![
        ("url", LINK),
        ("topic", "Week 3"),
        ("start", "2026-07-30T15:00:00-07:00"),
    ]
}

fn with<'a>(extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut args: Vec<(&'a str, &'a str)> = base();
    for (name, value) in extra {
        args.retain(|(n, _)| n != name);
        args.push((name, value));
    }
    args
}

fn json(args: &[(&str, &str)]) -> serde_json::Value {
    let mut args = args.to_vec();
    args.retain(|(n, _)| *n != "as");
    args.push(("as", "application/json"));
    let (_, body) = issue(LINK_SCHEDULE, &args).unwrap();
    serde_json::from_str(&body).unwrap()
}

fn invalid_name(err: &Error) -> &str {
    match err {
        Error::InvalidArgument { name, .. } => name,
        other => panic!("not an InvalidArgument: {other}"),
    }
}

#[test]
fn the_three_faces_under_no_capability_at_all() {
    let none = Capability::scoped(Vec::<String>::new());
    let (ty, body) = issue_as(LINK_SCHEDULE, &base(), &none).unwrap();
    assert_eq!((ty.as_str(), body.as_str()), ("text/plain", LINK));
    for face in FACES {
        let (ty, _) = issue_as(LINK_SCHEDULE, &with(&[("as", face)]), &none).unwrap();
        assert_eq!(ty, face);
    }
}

#[test]
fn the_backend_declares_no_capability() {
    let description = kernel().describe_pattern(LINK_SCHEDULE).unwrap();
    assert_eq!(description.id, "meeting-link-schedule");
    let spec = &description.action_specs()[0];
    assert_eq!(spec.verb, Verb::Sink);
    assert!(spec.requires.is_empty(), "{:?}", spec.requires);
    let required: Vec<&str> = spec
        .inputs
        .iter()
        .filter(|i| i.required)
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(required, ["url", "topic", "start"]);
    for name in NOT_FOR_A_LINK {
        assert!(spec.inputs.iter().all(|i| i.name != name), "{name}");
    }
}

#[test]
fn each_link_rule_is_refused_by_name_without_repeating_the_link() {
    let long = format!("https://meet.example.org/{}", "a".repeat(2048));
    let cases: [(&str, &str); 11] = [
        ("http://meet.example.org/j/1?pwd=PASSCODE-9f31", "not https"),
        ("ftp://meet.example.org/j/1?pwd=PASSCODE-9f31", "not https"),
        ("https://", "no host"),
        (
            "https://ada:PASSCODE-9f31@meet.example.org/j/1",
            "user name or password",
        ),
        (
            "https://ada@meet.example.org/j/1?pwd=PASSCODE-9f31",
            "user name or password",
        ),
        (long.as_str(), "2,048"),
        (
            "https://meet.example.org/j/1 ?pwd=PASSCODE-9f31",
            "space or a control",
        ),
        (
            "https://meet.example.org/j/1\u{7}?pwd=PASSCODE-9f31",
            "space or a control",
        ),
        ("PASSCODE-9f31", "not an absolute https link"),
        (
            "https:meet.example.org/j/1?pwd=PASSCODE-9f31",
            "not an absolute https link",
        ),
        (
            "https:/meet.example.org/j/1?pwd=PASSCODE-9f31",
            "not an absolute https link",
        ),
    ];
    for (url, rule) in cases {
        let err = issue(LINK_SCHEDULE, &with(&[("url", url)])).unwrap_err();
        assert_eq!(invalid_name(&err), "url", "{url}");
        let text = err.to_string();
        assert!(text.contains(rule), "{url}: {text}");
        assert!(!text.contains("PASSCODE"), "{text}");
        assert!(!text.contains("example.org"), "{text}");
        assert!(!text.contains("aaaa"), "{text}");
    }
    // At the limit is admitted.
    let at_limit = format!("https://m.example/{}", "a".repeat(2048 - 18));
    assert_eq!(at_limit.len(), 2048);
    assert!(issue(LINK_SCHEDULE, &with(&[("url", &at_limit)])).is_ok());
    // A missing link is named.
    let args: Vec<_> = base().into_iter().filter(|(n, _)| *n != "url").collect();
    let err = issue(LINK_SCHEDULE, &args).unwrap_err();
    assert!(
        matches!(&err, Error::MissingArgument(n) if n == "url"),
        "{err}"
    );
}

/// A link outside ASCII is answered as one ASCII link, the same in every face.
#[test]
fn a_link_outside_ascii_is_one_link_in_every_face() {
    let written = "https://b\u{fc}cher.example/caf\u{e9}?pwd=\u{202e}a>b";
    let answered = "https://xn--bcher-kva.example/caf%C3%A9?pwd=%E2%80%AEa%3Eb";
    let args = with(&[("url", written)]);
    let (_, text) = issue(LINK_SCHEDULE, &args).unwrap();
    assert_eq!(text, answered);
    let envelope = json(&with(&[("url", written), ("as", "application/json")]));
    assert_eq!(envelope["join_url"], answered);
    let triples = turtle(&args);
    let conference = triples
        .iter()
        .find(|t| t.predicate.as_str() == format!("{ICAL}conference"))
        .unwrap();
    assert_eq!(conference.object.to_string(), format!("<{answered}>"));
    // Written either way, it is the same event.
    assert_eq!(
        subject(&triples),
        subject(&turtle(&with(&[("url", answered)])))
    );
}

#[test]
fn zoom_arguments_are_refused_by_name_never_ignored() {
    for name in NOT_FOR_A_LINK {
        for iri in [LINK_SCHEDULE, FACADE] {
            let mut args = with(&[(name, "true")]);
            args.push(("provider", "link"));
            let err = issue(iri, &args).unwrap_err();
            assert_eq!(invalid_name(&err), name, "{iri}: {err}");
            assert!(err.to_string().contains("plain link"), "{err}");
        }
    }
}

#[test]
fn time_rules_are_zooms() {
    // An offset is converted to UTC.
    assert_eq!(json(&base())["start_time"], "2026-07-30T22:00:00Z");
    // A local time in its zone is converted to UTC.
    let local = with(&[
        ("start", "2026-07-30T15:00:00"),
        ("timezone", "America/Los_Angeles"),
    ]);
    assert_eq!(json(&local)["start_time"], "2026-07-30T22:00:00Z");
    // A daylight saving gap and an overlap are refused, naming start.
    for start in ["2026-03-08T02:30:00", "2026-11-01T01:30:00"] {
        let err = issue(
            LINK_SCHEDULE,
            &with(&[("start", start), ("timezone", "America/New_York")]),
        )
        .unwrap_err();
        assert_eq!(invalid_name(&err), "start", "{start}");
        assert!(err.to_string().contains("DST gap or overlap"), "{err}");
    }
    // An unknown zone is named.
    let err = issue(LINK_SCHEDULE, &with(&[("timezone", "Mars/Olympus")])).unwrap_err();
    assert_eq!(invalid_name(&err), "timezone");
    // Not a date.
    let err = issue(LINK_SCHEDULE, &with(&[("start", "2026-02-30T10:00:00Z")])).unwrap_err();
    assert_eq!(invalid_name(&err), "start");
    // A local time with no zone names no instant here: there is no account zone.
    let err = issue(LINK_SCHEDULE, &with(&[("start", "2026-07-30T15:00:00")])).unwrap_err();
    assert_eq!(invalid_name(&err), "start");
    assert!(err.to_string().contains("timezone"), "{err}");
    // Duration and attendees are held as Zoom's are.
    let err = issue(LINK_SCHEDULE, &with(&[("duration", "0")])).unwrap_err();
    assert_eq!(invalid_name(&err), "duration");
    let err = issue(LINK_SCHEDULE, &with(&[("attendees", "not-an-address")])).unwrap_err();
    assert_eq!(invalid_name(&err), "attendees");
}

#[test]
fn the_envelope_has_no_meeting_key() {
    let envelope = json(&with(&[
        ("as", "application/json"),
        ("attendees", "pat@example.invalid"),
        ("agenda", "Chapter 3"),
    ]));
    let object = envelope.as_object().unwrap();
    assert!(!object.contains_key("meeting"), "{envelope}");
    assert!(!object.contains_key("start_url"), "{envelope}");
    assert!(!object.contains_key("id"), "{envelope}");
    assert_eq!(envelope["provider"], "link");
    assert_eq!(envelope["join_url"], LINK);
    assert_eq!(envelope["duration"], 30);
    assert_eq!(envelope["agenda"], "Chapter 3");
    assert_eq!(envelope["attendees"][0], "pat@example.invalid");
    let event = envelope["event"].as_str().unwrap();
    assert!(event.starts_with(LINK_EVENT_PREFIX), "{event}");
    assert!(!event.starts_with("urn:meeting:id:"), "{event}");
}

fn turtle(args: &[(&str, &str)]) -> Vec<oxrdf::Triple> {
    let mut args = args.to_vec();
    args.push(("as", "text/turtle"));
    let (_, body) = issue(LINK_SCHEDULE, &args).unwrap();
    ikigai_conformance::rdf::parse("text/turtle", body.as_bytes()).unwrap()
}

fn subject(triples: &[oxrdf::Triple]) -> String {
    let subjects: std::collections::BTreeSet<String> =
        triples.iter().map(|t| t.subject.to_string()).collect();
    assert_eq!(subjects.len(), 1, "one event: {subjects:?}");
    subjects.into_iter().next().unwrap()
}

#[test]
fn the_graph_names_its_event_stably_and_has_no_blank_node() {
    let triples = turtle(&with(&[("attendees", "pat@example.invalid")]));
    for t in &triples {
        assert!(
            matches!(t.subject, oxrdf::NamedOrBlankNode::NamedNode(_)),
            "{t}"
        );
        assert!(!matches!(t.object, Term::BlankNode(_)), "{t}");
    }
    let name = subject(&triples);
    assert!(name.starts_with(&format!("<{LINK_EVENT_PREFIX}")), "{name}");
    let conference = triples
        .iter()
        .find(|t| t.predicate.as_str() == format!("{ICAL}conference"))
        .unwrap();
    assert_eq!(conference.object.to_string(), format!("<{LINK}>"));

    // The same call twice is the same name, and it is the JSON face's `event`.
    assert_eq!(subject(&turtle(&base())), name);
    let envelope = json(&with(&[("as", "application/json")]));
    assert_eq!(format!("<{}>", envelope["event"].as_str().unwrap()), name);
    // The same instant written another way is the same event; a new title is too.
    let same = with(&[("start", "2026-07-30T22:00:00Z"), ("topic", "Renamed")]);
    assert_eq!(subject(&turtle(&same)), name);
    // Another instant or another link is another event.
    assert_ne!(
        subject(&turtle(&with(&[("start", "2026-08-06T22:00:00Z")]))),
        name
    );
    assert_ne!(
        subject(&turtle(&with(&[("url", "https://meet.example.org/j/2")]))),
        name
    );
}

#[test]
fn the_facade_keeps_zoom_the_default_and_routes_provider_link() {
    let facade = kernel().describe_pattern(FACADE).unwrap();
    let spec = &facade.action_specs()[0];
    let provider = spec.inputs.iter().find(|i| i.name == "provider").unwrap();
    assert!(!provider.required);
    assert_eq!(provider.one_of, ["zoom", "link"]);
    assert_eq!(provider.default.as_deref(), Some("zoom"));

    let mut args = base();
    args.push(("provider", "link"));
    assert_eq!(issue(FACADE, &args).unwrap().1, LINK);

    // An unknown provider is named.
    let mut args = base();
    args.push(("provider", "teams"));
    assert_eq!(invalid_name(&issue(FACADE, &args).unwrap_err()), "provider");

    // Zoom (the facade's default, and the backend) refuses a join link by name, before any
    // secret is read or any request is sent: the reader and transport here panic.
    for iri in [FACADE, ZOOM] {
        let err = issue(iri, &base()).unwrap_err();
        assert_eq!(invalid_name(&err), "url", "{iri}");
        assert!(!err.to_string().contains("PASSCODE"), "{err}");
    }
}

#[test]
fn the_facade_needs_what_its_default_needs_even_for_a_link() {
    // The facade's one Sink declares Zoom's two families, and a declaration is per action,
    // not per argument: a caller holding neither is refused before the facade runs. The
    // backend's own door answers them.
    let none = Capability::scoped(Vec::<String>::new());
    let mut args = base();
    args.push(("provider", "link"));
    let err = issue_as(FACADE, &args, &none).unwrap_err();
    assert_eq!(err.class(), FailureClass::Denied, "{err}");
    let spec = &kernel().describe_pattern(FACADE).unwrap().action_specs()[0].clone();
    assert_eq!(spec.requires, [CAP_NET, CAP_SECRET_READ]);
    assert!(issue_as(LINK_SCHEDULE, &base(), &none).is_ok());
    // The families alone (no Zoom host or secret name) are enough for a link: nothing is
    // checked beyond them because nothing is reached.
    let families = Capability::scoped(["urn:cap:net:example.com", "urn:cap:secret:read:other"]);
    assert_eq!(issue_as(FACADE, &args, &families).unwrap().1, LINK);
}

#[test]
fn a_link_meeting_name_answers_where_the_link_lives() {
    let kernel = kernel();
    for verb in [Verb::Source, Verb::Sink, Verb::Delete] {
        let req = request(verb, "urn:meeting:id:link-week-3", &[("topic", "x")]);
        let err = futures::executor::block_on(kernel.issue(req, &Capability::root())).unwrap_err();
        assert!(err.to_string().contains(LINK_NOT_STORED), "{verb:?}: {err}");
    }
}

#[test]
fn conforms() {
    let space = Arc::new(link_space());
    let kernel = Kernel::new(space.clone());
    let report = Suite::new()
        .body_space(space.clone())
        .host_named_space("ikigai_meeting::link_space()", space)
        .required_on_mutating()
        .check_failures()
        // A Sink only by the facade's shape: it sends nothing, reads nothing and stores
        // nothing, so there is no write to withhold.
        .opt_out_check(
            "meeting-link-schedule",
            ikigai_conformance::Check::Authority,
            "writes nothing: no request, no secret read, nothing stored; the answer is a \
             function of the arguments, so there is no write to withhold",
        )
        .fixture(
            ikigai_conformance::Fixture::new("meeting-link-schedule", Verb::Sink)
                .arg("url", LINK)
                .arg("start", "2026-07-30T22:00:00Z"),
        )
        .run_blocking(&kernel);
    eprintln!("{report}");
    assert!(report.is_clean(), "{report}");
    assert_eq!(report.endpoints, 1, "{report}");
    assert_eq!(report.actions, 1, "{report}");
}
