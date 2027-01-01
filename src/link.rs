//! `urn:meeting:link:schedule`: the plain-link backend. The teacher gives the join link of a
//! meeting on any platform; this backend checks it and answers it in the same three faces as
//! Zoom. It makes no request, reads no secret and stores nothing: the class's own session holds
//! its link, so a second copy here could only disagree with it.

use super::{
    agenda_spec, attendees_arg, attendees_spec, content_spec, duration_arg, duration_spec,
    face_arg, face_spec, invalid, optional, repr, required, start_spec, start_value, timezone_arg,
    timezone_spec, ttl_iri, ttl_str, DEFAULT_MINUTES, FACES, XSD_STRING,
};
use async_trait::async_trait;
use chrono::{DateTime, SecondsFormat, Utc};
use ikigai_core::{
    ArgSpec, ContentId, Description, Endpoint, EndpointSpace, Error, Exact, FailureClass,
    Invocation, Representation, Result, Verb,
};
use serde_json::json;

/// The plain-link backend's IRI.
pub const LINK_SCHEDULE: &str = "urn:meeting:link:schedule";

/// Its description id and catalog label.
pub(crate) const LINK_ID: &str = "meeting-link-schedule";

/// The provider name: `provider=link` on the facade, `schema:provider "link"` in the graph, and
/// the `link-` a `urn:meeting:id:{m}` would carry.
pub const LINK_PROVIDER: &str = "link";

/// The prefix of the event's stable name in the shareable graph and the JSON envelope. It is
/// not under `urn:meeting:id:`, since nothing is stored for a read to find.
pub const LINK_EVENT_PREFIX: &str = "urn:meeting:link:event:";

/// The longest link admitted, in characters.
pub const MAX_LINK_CHARS: usize = 2048;

/// The answer Source, Sink and Delete give on `urn:meeting:id:link-…`.
pub const LINK_NOT_STORED: &str = "A plain meeting link is not stored by ikigai-meeting: \
     read, change or remove it where the class's session holds it.";

/// The arguments that mean something to Zoom and nothing to a plain link. Each is refused by
/// name, never ignored: a teacher who asks for a waiting room must not believe there is one.
pub const NOT_FOR_A_LINK: [&str; 5] = [
    "teacher",
    "waiting_room",
    "join_before_host",
    "authenticated_join",
    "auto_recording",
];

/// The space that binds [`LINK_SCHEDULE`]. It takes nothing: no transport, no keystore, no
/// configuration, because the backend uses none.
pub fn link_space() -> EndpointSpace {
    EndpointSpace::new().bind(Exact::new(LINK_SCHEDULE), LinkBackend)
}

/// `urn:meeting:link:schedule`: answers a teacher's own meeting link, checked, in the three
/// faces. Declares no capability.
#[derive(Clone, Copy, Debug, Default)]
pub struct LinkBackend;

#[async_trait]
impl Endpoint for LinkBackend {
    async fn invoke(&self, inv: &Invocation<'_>) -> Result<Representation> {
        schedule(inv)
    }

    fn name(&self) -> &str {
        LINK_ID
    }

    fn describe(&self) -> Description {
        Description::new(LINK_ID)
            .summary(
                "Schedule a session on any platform from the teacher's own meeting link. \
                 Checks the link and the time and answers the join link (text), the shareable \
                 graph (as=text/turtle, ical:conference) or the envelope \
                 (as=application/json). Makes no request, reads no secret, stores nothing.",
            )
            .verb(Verb::Sink)
            .input(url_spec())
            .input(
                ArgSpec::new("topic")
                    .summary("the meeting title")
                    .class(XSD_STRING),
            )
            .input(start_spec())
            .input(
                duration_spec()
                    .default_value(DEFAULT_MINUTES.to_string())
                    .optional(),
            )
            .input(link_timezone_spec())
            .input(attendees_spec())
            .input(agenda_spec())
            .input(content_spec())
            .input(face_spec())
            .output(FACES[0])
            .output(FACES[1])
            .output(FACES[2])
            // Only an input outside its rules, which is `permanent`.
            .fails(FailureClass::Permanent)
    }
}

/// The join link, as the facade and the backend declare it.
pub(crate) fn url_spec() -> ArgSpec {
    ArgSpec::new("url")
        .summary(
            "the meeting's join link on any platform: https, with a host, no user name or \
             password, at most 2,048 characters, no spaces",
        )
        .class("http://www.w3.org/2001/XMLSchema#anyURI")
}

fn link_timezone_spec() -> ArgSpec {
    timezone_spec().summary(
        "IANA zone for a local start time (e.g. America/Los_Angeles); a local start needs one",
    )
}

/// Schedule from a plain link: every rule checked, nothing sent, nothing read, nothing stored.
pub(crate) fn schedule(inv: &Invocation<'_>) -> Result<Representation> {
    for name in NOT_FOR_A_LINK {
        if inv.request.args.contains_key(name) {
            return Err(invalid(
                name,
                "means nothing for a plain link, whose platform's own settings apply; \
                 set it on that platform",
            ));
        }
    }
    let url = link_url(inv)?;
    let topic = required(inv, "topic")?;
    let start = required(inv, "start")?.trim().to_string();
    let (_, zone) = timezone_arg(inv)?;
    // The same checks as Zoom's, by the same code: calendar validity, the zone, gaps and
    // overlaps.
    let start = start_value(&start, zone)?;
    // Zoom falls back to its account's zone for a local time; a plain link has no account,
    // so a local time without a zone names no instant.
    let start = DateTime::parse_from_rfc3339(&start)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| {
            invalid(
                "start",
                "a local time without `timezone`; give an offset (Z or ±hh:mm) or an IANA \
                 timezone",
            )
        })?;
    let duration = duration_arg(inv)?.unwrap_or(DEFAULT_MINUTES);
    let attendees = attendees_arg(inv)?.unwrap_or_default();
    let agenda = optional(inv, "agenda")?.or(optional(inv, "content")?);
    let face = face_arg(inv)?;
    let meeting = LinkMeeting {
        join_url: url,
        topic,
        start_time: start.to_rfc3339_opts(SecondsFormat::AutoSi, true),
        duration,
        attendees,
        agenda,
    };
    Ok(meeting.face(&face))
}

/// The `url`, held to the link's rules. A refusal names `url` and the rule, and never repeats
/// the link: a meeting link often carries its own passcode.
fn link_url(inv: &Invocation<'_>) -> Result<String> {
    let raw = match inv.inline_str("url") {
        Ok(raw) => raw,
        Err(Error::MissingArgument(_)) => return Err(Error::MissingArgument("url".to_string())),
        Err(_) => return Err(invalid("url", "expected an inline UTF-8 value")),
    };
    check_link(raw).map_err(|rule| invalid("url", rule))
}

/// The link as the URL standard writes it (a name outside ASCII as `xn--`, a path outside ASCII
/// percent-encoded), so every face answers one ASCII link; or the rule it breaks.
pub(crate) fn check_link(raw: &str) -> std::result::Result<String, &'static str> {
    if raw.chars().count() > MAX_LINK_CHARS {
        return Err("longer than 2,048 characters");
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("contains a space or a control character");
    }
    let parsed = match url::Url::parse(raw) {
        Ok(parsed) => parsed,
        Err(url::ParseError::EmptyHost) => return Err("has no host"),
        Err(_) => return Err("not an absolute https link"),
    };
    if parsed.scheme() != "https" {
        return Err("not https; a meeting link must use https");
    }
    // The URL standard also reads `https:host` and `https:/host` as links. A person who wrote
    // one of those made a slip, so it is refused and not repaired.
    if !raw
        .get(..8)
        .is_some_and(|start| start.eq_ignore_ascii_case("https://"))
    {
        return Err("not an absolute https link");
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err("has no host");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("carries a user name or password; give the link without them");
    }
    Ok(parsed.into())
}

/// A session's meeting from a plain link. Nothing here is stored.
struct LinkMeeting {
    join_url: String,
    topic: String,
    /// In UTC.
    start_time: String,
    duration: u32,
    attendees: Vec<String>,
    agenda: Option<String>,
}

impl LinkMeeting {
    /// The event's stable name: [`LINK_EVENT_PREFIX`] and the 64 hex digits of the BLAKE3
    /// digest of the join link and the start instant in UTC. The same link at the same instant is
    /// the same event; a new title or length is not a new one.
    fn name(&self) -> String {
        format!(
            "{LINK_EVENT_PREFIX}{}",
            event_key(&self.join_url, &self.start_time)
        )
    }

    /// The shareable graph: an `ical:Vevent` named by [`Self::name`], no blank node.
    fn turtle(&self) -> Vec<u8> {
        let mut s = String::new();
        s.push_str("@prefix ical: <http://www.w3.org/2002/12/cal/ical#> .\n");
        s.push_str("@prefix schema: <https://schema.org/> .\n");
        s.push_str("@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\n");
        s.push_str(&format!("{} a ical:Vevent ;\n", ttl_iri(&self.name())));
        s.push_str(&format!(
            "    schema:provider {} ;\n",
            ttl_str(LINK_PROVIDER)
        ));
        s.push_str(&format!("    ical:summary {} ;\n", ttl_str(&self.topic)));
        if let Some(agenda) = &self.agenda {
            s.push_str(&format!("    ical:description {} ;\n", ttl_str(agenda)));
        }
        s.push_str(&format!(
            "    ical:conference {} ;\n",
            ttl_iri(&self.join_url)
        ));
        for attendee in &self.attendees {
            s.push_str(&format!(
                "    ical:attendee {} ;\n",
                ttl_iri(&format!("mailto:{attendee}"))
            ));
        }
        s.push_str(&format!(
            "    ical:dtstart {}^^xsd:dateTime ;\n",
            ttl_str(&self.start_time)
        ));
        s.push_str(&format!(
            "    ical:duration \"PT{}M\"^^xsd:duration .\n",
            self.duration
        ));
        s.into_bytes()
    }

    /// The envelope. No `meeting` key: there is no stored meeting for `urn:meeting:id:{m}` to
    /// read. `event` is the graph's subject.
    fn json_envelope(&self) -> Vec<u8> {
        let envelope = json!({
            "event": self.name(),
            "provider": LINK_PROVIDER,
            "join_url": self.join_url,
            "topic": self.topic,
            "agenda": self.agenda,
            "start_time": self.start_time,
            "duration": self.duration,
            "attendees": self.attendees,
        });
        serde_json::to_vec(&envelope).unwrap_or_default()
    }

    fn face(self, face: &str) -> Representation {
        match face {
            "text/turtle" => repr("text/turtle", self.turtle()),
            "application/json" => repr("application/json", self.json_envelope()),
            _ => repr("text/plain", self.join_url.into_bytes()),
        }
    }
}

/// The BLAKE3 digest ([`ContentId`]) of the link, a NUL and the UTC start, in hex. A name, not a
/// secret: the graph that carries it carries the link too.
pub(crate) fn event_key(join_url: &str, start_utc: &str) -> String {
    let id = ContentId::of(format!("{join_url}\0{start_utc}").as_bytes()).to_string();
    id.strip_prefix("b3:").unwrap_or(&id).to_string()
}
