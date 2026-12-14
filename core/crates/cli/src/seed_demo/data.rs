//! The demo dataset of `jobtracker seed-demo`: entirely fictional companies (on `.example` domains), postings, a
//! candidate called Alex Example, skills, scans and captures. Every date is "days before `--today`", so the data
//! always looks recent. `seed_demo.rs` applies it through the product's own code paths.

use types::domain::{PositionStatus, ScrapeStatus, SkillLevel, SnapshotStatus, Source};

pub struct CompanySeed {
    pub name: &'static str,
    /// `careers.<domain>/jobs` is the careers URL (unless `has_careers_url` is false), `www.<domain>` the website.
    pub domain: &'static str,
    pub has_careers_url: bool,
    pub status: ScrapeStatus,
    pub adapter: &'static str,
    pub scrape_note: &'static str,
    pub notes: &'static str,
    /// One paragraph about the company, used in its postings' descriptions.
    pub blurb: &'static str,
    pub created_days_ago: i64,
    pub scanned_days_ago: Option<i64>,
    pub checked_manually_days_ago: Option<i64>,
}

const COMPANY: CompanySeed = CompanySeed {
    name: "",
    domain: "",
    has_careers_url: true,
    status: ScrapeStatus::Ok,
    adapter: "",
    scrape_note: "",
    notes: "",
    blurb: "",
    created_days_ago: 75,
    scanned_days_ago: Some(0),
    checked_manually_days_ago: None,
};

pub const COMPANIES: &[CompanySeed] = &[
    CompanySeed {
        name: "Northwind Robotics",
        domain: "northwind-robotics.example",
        adapter: "greenhouse",
        notes: "Warehouse robots. Strong engineering blog; the fleet team works mostly in Rust.",
        blurb: "Northwind Robotics builds autonomous mobile robots for warehouses and runs a fleet of more than \
                4,000 of them for customers across Europe.",
        ..COMPANY
    },
    CompanySeed {
        name: "Bluefin Analytics",
        domain: "bluefin-analytics.example",
        adapter: "lever",
        blurb: "Bluefin Analytics gives retailers a real-time view of demand, stock and pricing, processing billions \
                of events a day.",
        ..COMPANY
    },
    CompanySeed {
        name: "Copperleaf Health",
        domain: "copperleaf-health.example",
        adapter: "ashby",
        notes: "Digital health records for clinics. Series B, ~180 people.",
        blurb: "Copperleaf Health builds the patient record platform used by 1,200 clinics, with privacy and \
                auditability at its core.",
        ..COMPANY
    },
    CompanySeed {
        name: "Halcyon Grid",
        domain: "halcyon-grid.example",
        adapter: "workable",
        notes: "Energy forecasting for grid operators. Offer stage!",
        blurb: "Halcyon Grid forecasts electricity demand and renewable output for grid operators in six countries.",
        ..COMPANY
    },
    CompanySeed {
        name: "Lumen & Loom",
        domain: "lumen-and-loom.example",
        adapter: "html",
        notes: "Collaborative design tool. Careers page is a custom site: the scan saves it for review.",
        blurb: "Lumen & Loom makes a collaborative design tool loved by small studios and product teams.",
        ..COMPANY
    },
    CompanySeed {
        name: "Quillstone Labs",
        domain: "quillstone-labs.example",
        adapter: "smartrecruiters",
        blurb: "Quillstone Labs is an applied AI lab building evaluation and safety tooling for language models.",
        ..COMPANY
    },
    CompanySeed {
        name: "Meridian Freight",
        domain: "meridian-freight.example",
        status: ScrapeStatus::Unscrapable,
        adapter: "html",
        scrape_note: "Jobs load in a cross-origin iframe behind a cookie wall; check the page by hand.",
        blurb: "Meridian Freight plans and tracks road freight for 9,000 carriers across the Benelux and Germany.",
        scanned_days_ago: Some(2),
        checked_manually_days_ago: Some(1),
        ..COMPANY
    },
    CompanySeed {
        name: "Orchard Ledger",
        domain: "orchard-ledger.example",
        adapter: "ashby",
        notes: "Fintech: accounting and payments for SMEs. Interviewing for the payments team.",
        blurb: "Orchard Ledger runs accounting and payments for 60,000 small businesses in Italy and Spain.",
        ..COMPANY
    },
    CompanySeed {
        name: "Tidewater Bio",
        domain: "tidewater-bio.example",
        status: ScrapeStatus::Untested,
        notes: "Added last week, not scanned yet.",
        blurb: "Tidewater Bio designs enzymes with machine learning and a fully automated wet lab.",
        created_days_ago: 9,
        scanned_days_ago: None,
        ..COMPANY
    },
    CompanySeed {
        name: "Paperplane Studio",
        domain: "paperplane-studio.example",
        status: ScrapeStatus::Paused,
        adapter: "lever",
        scrape_note: "Hiring freeze announced; paused until the spring.",
        blurb: "Paperplane Studio is an independent game studio making cosy puzzle games.",
        scanned_days_ago: Some(38),
        ..COMPANY
    },
    CompanySeed {
        name: "Granite Peak Security",
        domain: "granite-peak-security.example",
        adapter: "smartrecruiters",
        blurb: "Granite Peak Security protects 3 million endpoints with a lightweight agent and a detection platform.",
        ..COMPANY
    },
    CompanySeed {
        name: "Saffron Systems",
        domain: "saffron-systems.example",
        has_careers_url: false,
        status: ScrapeStatus::Untested,
        notes: "Referral from Jamie (ex-colleague). No public careers page; roles come by e-mail or LinkedIn.",
        blurb: "Saffron Systems is a 20-person startup building scheduling software for hospitals.",
        created_days_ago: 30,
        scanned_days_ago: None,
        ..COMPANY
    },
];

pub struct SkillSeed {
    pub name: &'static str,
    pub category: &'static str,
    pub aliases: &'static [&'static str],
    /// What `/skills` decided.
    pub level: SkillLevel,
    /// What the user picked on the Skills page afterwards (`level_set_by_user`).
    pub user_level: Option<SkillLevel>,
}

const SKILL: SkillSeed = SkillSeed {
    name: "",
    category: "",
    aliases: &[],
    level: SkillLevel::Unknown,
    user_level: None,
};

pub const SKILLS: &[SkillSeed] = &[
    SkillSeed {
        name: "Rust",
        category: "language",
        aliases: &["rustlang"],
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "Python",
        category: "language",
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "TypeScript",
        category: "language",
        aliases: &["ts"],
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "Go",
        category: "language",
        aliases: &["golang"],
        level: SkillLevel::Learning,
        ..SKILL
    },
    SkillSeed {
        name: "Kotlin",
        category: "language",
        user_level: Some(SkillLevel::Unknown),
        ..SKILL
    },
    SkillSeed {
        name: "C++",
        category: "language",
        aliases: &["cpp"],
        ..SKILL
    },
    SkillSeed {
        name: "Embedded C",
        category: "language",
        ..SKILL
    },
    SkillSeed {
        name: "PostgreSQL",
        category: "database",
        aliases: &["postgres", "psql"],
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "Redis",
        category: "database",
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "Kafka",
        category: "data",
        aliases: &["apache kafka"],
        level: SkillLevel::Learning,
        ..SKILL
    },
    SkillSeed {
        name: "Spark",
        category: "data",
        aliases: &["apache spark", "pyspark"],
        ..SKILL
    },
    SkillSeed {
        name: "Kubernetes",
        category: "infra",
        aliases: &["k8s"],
        level: SkillLevel::Unknown,
        user_level: Some(SkillLevel::Learning),
    },
    SkillSeed {
        name: "Terraform",
        category: "infra",
        user_level: Some(SkillLevel::Learning),
        ..SKILL
    },
    SkillSeed {
        name: "Docker",
        category: "infra",
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "AWS",
        category: "cloud",
        aliases: &["amazon web services"],
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "GCP",
        category: "cloud",
        aliases: &["google cloud"],
        ..SKILL
    },
    SkillSeed {
        name: "React",
        category: "framework",
        level: SkillLevel::Known,
        ..SKILL
    },
    SkillSeed {
        name: "gRPC",
        category: "framework",
        level: SkillLevel::Learning,
        ..SKILL
    },
    SkillSeed {
        name: "ROS",
        category: "framework",
        aliases: &["ros 2", "ros2"],
        ..SKILL
    },
    SkillSeed {
        name: "PyTorch",
        category: "ai_ml",
        ..SKILL
    },
    SkillSeed {
        name: "LLM evaluation",
        category: "ai_ml",
        aliases: &["evals"],
        level: SkillLevel::Learning,
        ..SKILL
    },
    SkillSeed {
        name: "Observability",
        category: "practice",
        aliases: &["opentelemetry"],
        ..SKILL
    },
    SkillSeed {
        name: "CI/CD",
        category: "practice",
        level: SkillLevel::Known,
        ..SKILL
    },
];

pub struct PositionSeed {
    /// Stable handle used by `PREPS` and the tests.
    pub key: &'static str,
    pub company: &'static str,
    pub title: &'static str,
    pub location: &'static str,
    pub salary: &'static str,
    pub source: Source,
    /// Final status. Applied-and-later ones go through `applied` first, like a real application.
    pub status: PositionStatus,
    pub seen_days_ago: i64,
    pub posted_days_ago: Option<i64>,
    pub applied_days_ago: Option<i64>,
    pub interviewed_days_ago: Option<i64>,
    pub rejected_days_ago: Option<i64>,
    /// `Some(n)`: the posting disappeared n days ago.
    pub closed_days_ago: Option<i64>,
    /// One or two sentences on the role; the rest of the description is generated. Empty: no description yet
    /// (`fetch_details` pending).
    pub summary: &'static str,
    pub score: Option<i32>,
    pub rationale: &'static str,
    /// Scored against an older profile version.
    pub stale: bool,
    pub required: &'static [&'static str],
    pub optional: &'static [&'static str],
    pub next_action: &'static str,
    pub contact: &'static str,
    pub notes: &'static str,
    /// (days ago, text)
    pub comments: &'static [(i64, &'static str)],
}

const POSITION: PositionSeed = PositionSeed {
    key: "",
    company: "",
    title: "",
    location: "Remote (EU)",
    salary: "",
    source: Source::Scan,
    status: PositionStatus::New,
    seen_days_ago: 1,
    posted_days_ago: None,
    applied_days_ago: None,
    interviewed_days_ago: None,
    rejected_days_ago: None,
    closed_days_ago: None,
    summary: "",
    score: None,
    rationale: "",
    stale: false,
    required: &[],
    optional: &[],
    next_action: "",
    contact: "",
    notes: "",
    comments: &[],
};

pub const POSITIONS: &[PositionSeed] = &[
    // ------------------------------------------------------------------ Northwind Robotics
    PositionSeed {
        key: "nw-backend",
        company: "Northwind Robotics",
        title: "Senior Backend Engineer, Fleet Platform",
        salary: "€85k–€105k",
        seen_days_ago: 2,
        posted_days_ago: Some(3),
        summary: "The fleet platform team owns the services that dispatch missions to thousands of robots, \
                  collect their telemetry and keep them safe when the network does not cooperate.",
        score: Some(91),
        rationale: "Rust and PostgreSQL in production for 5+ years, event-driven backends at scale; remote EU fits. \
                    Kubernetes is the one gap and it is listed as 'we will teach you'.",
        required: &["Rust", "PostgreSQL", "Kubernetes"],
        optional: &["gRPC", "Kafka"],
        ..POSITION
    },
    PositionSeed {
        key: "nw-ros",
        company: "Northwind Robotics",
        title: "Robotics Software Engineer (ROS 2)",
        location: "Munich, Germany",
        seen_days_ago: 6,
        posted_days_ago: Some(8),
        summary: "Work on the navigation stack of our robots: path planning, localisation and the glue between \
                  perception and motion control.",
        score: Some(58),
        rationale: "Strong systems background but no robotics or ROS experience; Munich on-site three days a week.",
        required: &["ROS", "C++"],
        optional: &["Python", "Docker"],
        ..POSITION
    },
    PositionSeed {
        key: "nw-sre",
        company: "Northwind Robotics",
        title: "Site Reliability Engineer",
        status: PositionStatus::NotInterested,
        seen_days_ago: 30,
        posted_days_ago: Some(31),
        summary: "Keep the fleet platform available around the clock across three regions.",
        score: Some(52),
        rationale: "Good infrastructure overlap, but the role is mostly on-call operations rather than building.",
        required: &["Kubernetes", "Terraform", "Observability"],
        optional: &["Go"],
        notes: "On-call one week in three. Not for me right now.",
        ..POSITION
    },
    PositionSeed {
        key: "nw-intern",
        company: "Northwind Robotics",
        title: "Software Engineering Intern",
        location: "Munich, Germany",
        seen_days_ago: 40,
        posted_days_ago: Some(41),
        closed_days_ago: Some(20),
        summary: "A six-month internship in one of our platform teams.",
        score: Some(35),
        rationale: "Internship, far below your level.",
        required: &["Python"],
        ..POSITION
    },
    PositionSeed {
        key: "nw-data",
        company: "Northwind Robotics",
        title: "Data Engineer, Telemetry",
        status: PositionStatus::Rejected,
        seen_days_ago: 53,
        posted_days_ago: Some(54),
        applied_days_ago: Some(50),
        rejected_days_ago: Some(44),
        summary: "Build the pipelines that turn robot telemetry into the datasets our ML and operations teams use.",
        score: Some(68),
        rationale: "Python and streaming experience match; Spark at scale is a gap.",
        required: &["Python", "Kafka", "Spark"],
        optional: &["AWS"],
        comments: &[(
            44,
            "Rejection e-mail: they went with someone with more Spark experience.",
        )],
        ..POSITION
    },
    // ------------------------------------------------------------------ Bluefin Analytics
    PositionSeed {
        key: "bf-data",
        company: "Bluefin Analytics",
        title: "Senior Data Platform Engineer",
        location: "Amsterdam, Netherlands (hybrid)",
        salary: "€90k–€110k",
        seen_days_ago: 4,
        posted_days_ago: Some(5),
        summary: "Own the ingestion layer that takes billions of retail events a day from Kafka into our query \
                  engine, and make it cheaper and faster every quarter.",
        score: Some(84),
        rationale: "Very close to your event-pipeline work at Fernwood; Spark is listed but secondary. Hybrid \
                    Amsterdam is on your list.",
        required: &["Python", "Kafka", "AWS"],
        optional: &["Spark", "Terraform"],
        ..POSITION
    },
    PositionSeed {
        key: "bf-analytics",
        company: "Bluefin Analytics",
        title: "Analytics Engineer",
        location: "Amsterdam, Netherlands",
        seen_days_ago: 12,
        posted_days_ago: Some(13),
        summary: "Model our core metrics in SQL and keep the dashboards our customers rely on honest.",
        score: Some(61),
        rationale: "SQL depth is there, but the role is analytics-heavy and less engineering than you want.",
        required: &["Python", "PostgreSQL"],
        optional: &["Spark"],
        ..POSITION
    },
    PositionSeed {
        key: "bf-staff",
        company: "Bluefin Analytics",
        title: "Staff Software Engineer, Query Engine",
        status: PositionStatus::Applied,
        seen_days_ago: 20,
        posted_days_ago: Some(22),
        applied_days_ago: Some(10),
        summary: "Lead the evolution of our columnar query engine, written in Rust, from single-node to \
                  distributed execution.",
        score: Some(79),
        rationale: "Rust and performance work match well; staff scope is a stretch but credible.",
        required: &["Rust", "gRPC"],
        optional: &["Kubernetes"],
        next_action: "Follow up with the recruiter if no reply by Friday",
        contact: "Priya N., Talent Partner",
        ..POSITION
    },
    PositionSeed {
        key: "bf-ml",
        company: "Bluefin Analytics",
        title: "Machine Learning Engineer, Forecasting",
        location: "Amsterdam, Netherlands",
        status: PositionStatus::Rejected,
        seen_days_ago: 62,
        posted_days_ago: Some(63),
        applied_days_ago: Some(57),
        rejected_days_ago: Some(45),
        summary: "Ship and operate the demand forecasting models behind our replenishment product.",
        score: Some(55),
        rationale: "Production Python is strong but there is little modelling experience on the CV.",
        required: &["Python", "PyTorch"],
        optional: &["AWS"],
        ..POSITION
    },
    // ------------------------------------------------------------------ Copperleaf Health
    PositionSeed {
        key: "cl-platform",
        company: "Copperleaf Health",
        title: "Platform Engineer",
        seen_days_ago: 3,
        posted_days_ago: Some(3),
        summary: "Build the internal platform our 30 product engineers deploy on: clusters, pipelines, \
                  observability and the paved road between them.",
        score: Some(88),
        rationale: "CI/CD and AWS are strengths and the health domain matches your interests; Terraform and Go \
                    are a stretch you are already learning.",
        required: &["Kubernetes", "Terraform", "AWS"],
        optional: &["Go", "Observability"],
        ..POSITION
    },
    PositionSeed {
        key: "cl-backend",
        company: "Copperleaf Health",
        title: "Backend Engineer, Patient Records",
        location: "Berlin, Germany",
        status: PositionStatus::Interviewed,
        seen_days_ago: 40,
        posted_days_ago: Some(42),
        applied_days_ago: Some(36),
        interviewed_days_ago: Some(27),
        summary: "Design the APIs behind the patient record, including consent management and the audit log \
                  regulators ask for.",
        score: Some(82),
        rationale: "Backend APIs with PostgreSQL are your core; the audit-heavy domain fits your fintech years.",
        required: &["Python", "PostgreSQL"],
        optional: &["Redis", "Docker"],
        next_action: "Prepare the system design round: consent and audit log",
        contact: "Jonas R., Engineering Manager",
        notes: "Round 1 (culture) went well. Round 2 is system design with two senior engineers.\n\nQuestions to \
                ask: how do they handle data residency? Who owns the on-call?",
        comments: &[
            (27, "First interview done: friendly team, strong focus on privacy."),
            (20, "Recruiter confirmed the second round for next week."),
        ],
        ..POSITION
    },
    PositionSeed {
        key: "cl-fullstack",
        company: "Copperleaf Health",
        title: "Full-Stack Engineer (TypeScript)",
        location: "Berlin, Germany",
        status: PositionStatus::Rejected,
        seen_days_ago: 68,
        posted_days_ago: Some(70),
        applied_days_ago: Some(64),
        rejected_days_ago: Some(60),
        closed_days_ago: Some(50),
        summary: "Work across our React front end and TypeScript services.",
        score: Some(63),
        rationale: "TypeScript and React are there, but the role is front-end leaning.",
        required: &["TypeScript", "React"],
        optional: &["PostgreSQL"],
        ..POSITION
    },
    PositionSeed {
        key: "cl-dataeng",
        company: "Copperleaf Health",
        title: "Data Engineer",
        location: "Berlin, Germany",
        seen_days_ago: 0,
        posted_days_ago: Some(1),
        summary: "Build the pipelines that feed our clinical analytics product, with privacy by design.",
        ..POSITION
    },
    PositionSeed {
        key: "cl-sre",
        company: "Copperleaf Health",
        title: "Senior Site Reliability Engineer",
        location: "Berlin, Germany",
        seen_days_ago: 20,
        posted_days_ago: Some(21),
        summary: "Make our platform boringly reliable, from incident response to capacity planning.",
        score: Some(54),
        rationale: "Infrastructure overlap, but SRE depth (on-call leadership, SLOs) is thin on the CV.",
        stale: true,
        required: &["Kubernetes", "Observability"],
        optional: &["Terraform"],
        ..POSITION
    },
    // ------------------------------------------------------------------ Halcyon Grid
    PositionSeed {
        key: "hg-forecasting",
        company: "Halcyon Grid",
        title: "Senior Software Engineer, Grid Forecasting",
        location: "Copenhagen, Denmark",
        salary: "DKK 780k",
        status: PositionStatus::Offer,
        seen_days_ago: 55,
        posted_days_ago: Some(56),
        applied_days_ago: Some(50),
        interviewed_days_ago: Some(41),
        summary: "Turn our forecasting research into reliable services that grid operators call every five minutes.",
        score: Some(86),
        rationale: "Python services with strict latency and reliability needs: exactly your profile. Copenhagen \
                    is on your relocation list.",
        required: &["Python", "PostgreSQL", "Docker"],
        optional: &["Kafka", "GCP"],
        next_action: "Decide on the offer by the end of next week",
        contact: "Mette L., Head of Engineering",
        comments: &[
            (
                41,
                "Technical interview: pairing on a forecasting API, went really well.",
            ),
            (30, "Final round with the CTO. Asked about relocation support."),
            (
                6,
                "Offer received: DKK 780k plus relocation package. Negotiating start date.",
            ),
        ],
        ..POSITION
    },
    PositionSeed {
        key: "hg-embedded",
        company: "Halcyon Grid",
        title: "Embedded Software Engineer",
        location: "Aarhus, Denmark",
        status: PositionStatus::NotInterested,
        seen_days_ago: 25,
        posted_days_ago: Some(26),
        summary: "Write firmware for the sensors we install in substations.",
        score: Some(38),
        rationale: "Firmware and embedded C: outside your experience.",
        required: &["Embedded C", "C++"],
        notes: "Firmware role, not my area.",
        ..POSITION
    },
    PositionSeed {
        key: "hg-devops",
        company: "Halcyon Grid",
        title: "DevOps Engineer",
        location: "Remote (Nordics)",
        status: PositionStatus::Applied,
        seen_days_ago: 30,
        posted_days_ago: Some(31),
        applied_days_ago: Some(24),
        summary: "Automate everything between a merged pull request and a forecast in production.",
        score: Some(72),
        rationale: "CI/CD and Docker are strong; Terraform and GCP would be new.",
        required: &["CI/CD", "Docker", "Terraform"],
        optional: &["GCP"],
        ..POSITION
    },
    PositionSeed {
        key: "hg-platform",
        company: "Halcyon Grid",
        title: "Platform Engineer, Kubernetes",
        location: "Copenhagen, Denmark",
        seen_days_ago: 0,
        ..POSITION
    },
    // ------------------------------------------------------------------ Lumen & Loom
    PositionSeed {
        key: "ll-frontend",
        company: "Lumen & Loom",
        title: "Senior Frontend Engineer, Canvas",
        location: "Lisbon, Portugal",
        seen_days_ago: 2,
        summary: "Work on the canvas at the heart of the editor: rendering, selection and real-time collaboration.",
        score: Some(66),
        rationale: "React and TypeScript are solid; canvas rendering experience is missing.",
        required: &["TypeScript", "React"],
        ..POSITION
    },
    PositionSeed {
        key: "ll-design-eng",
        company: "Lumen & Loom",
        title: "Design Engineer",
        location: "Remote",
        seen_days_ago: 9,
        summary: "Sit between design and engineering and build our component library.",
        score: Some(48),
        rationale: "Front-end heavy and design-driven; weak match.",
        required: &["TypeScript", "React"],
        ..POSITION
    },
    PositionSeed {
        key: "ll-backend",
        company: "Lumen & Loom",
        title: "Backend Engineer, Collaboration",
        location: "Lisbon, Portugal",
        status: PositionStatus::Interviewed,
        seen_days_ago: 26,
        applied_days_ago: Some(22),
        interviewed_days_ago: Some(12),
        summary: "Build the sync engine that lets twenty people edit the same file without stepping on each other.",
        score: Some(77),
        rationale: "Distributed systems and Rust experience fit the sync engine; Lisbon relocation is open.",
        required: &["Rust", "Redis"],
        optional: &["TypeScript", "PostgreSQL"],
        next_action: "Take-home exercise due Sunday",
        ..POSITION
    },
    // ------------------------------------------------------------------ Quillstone Labs
    PositionSeed {
        key: "ql-evals",
        company: "Quillstone Labs",
        title: "AI Evaluation Engineer",
        location: "London, UK",
        status: PositionStatus::Looking,
        seen_days_ago: 5,
        posted_days_ago: Some(6),
        summary: "Build the harnesses and datasets we use to measure what language models can and cannot do.",
        score: Some(74),
        rationale: "Strong Python and your side project on LLM evals are directly relevant; London is not on your \
                    list but they offer remote days.",
        required: &["Python", "LLM evaluation"],
        optional: &["PyTorch"],
        comments: &[(4, "Ask whether the role can be based in Amsterdam.")],
        ..POSITION
    },
    PositionSeed {
        key: "ql-mlinfra",
        company: "Quillstone Labs",
        title: "Senior ML Infrastructure Engineer",
        location: "London, UK",
        status: PositionStatus::Rejected,
        seen_days_ago: 47,
        posted_days_ago: Some(48),
        applied_days_ago: Some(43),
        interviewed_days_ago: Some(35),
        rejected_days_ago: Some(30),
        summary: "Run the GPU clusters our researchers train on.",
        score: Some(69),
        rationale: "Kubernetes and Python fit; no GPU cluster experience.",
        required: &["Kubernetes", "Python"],
        optional: &["PyTorch", "GCP"],
        ..POSITION
    },
    PositionSeed {
        key: "ql-research",
        company: "Quillstone Labs",
        title: "Research Engineer, Interpretability",
        location: "London, UK",
        seen_days_ago: 1,
        summary: "Help researchers turn interpretability ideas into experiments that run on real models.",
        ..POSITION
    },
    // ------------------------------------------------------------------ Meridian Freight (unscrapable: manual)
    PositionSeed {
        key: "mf-routing",
        company: "Meridian Freight",
        title: "Backend Engineer, Routing",
        location: "Rotterdam, Netherlands",
        source: Source::Manual,
        status: PositionStatus::Applied,
        seen_days_ago: 14,
        applied_days_ago: Some(8),
        summary: "Make our route optimiser faster and our ETAs more accurate.",
        score: Some(76),
        rationale: "Backend and PostgreSQL depth fit; Go is listed and you are learning it.",
        required: &["Go", "PostgreSQL"],
        optional: &["Kafka"],
        ..POSITION
    },
    PositionSeed {
        key: "mf-lead",
        company: "Meridian Freight",
        title: "Engineering Lead, Logistics Platform",
        location: "Rotterdam, Netherlands",
        source: Source::Manual,
        status: PositionStatus::Looking,
        seen_days_ago: 18,
        summary: "Lead a team of six engineers building the carrier-facing platform.",
        score: Some(57),
        rationale: "Technical fit is fine but you have not managed a team formally.",
        stale: true,
        required: &["Go", "AWS"],
        ..POSITION
    },
    // ------------------------------------------------------------------ Orchard Ledger
    PositionSeed {
        key: "ol-payments",
        company: "Orchard Ledger",
        title: "Senior Backend Engineer, Payments",
        status: PositionStatus::Interviewed,
        seen_days_ago: 21,
        posted_days_ago: Some(23),
        applied_days_ago: Some(15),
        interviewed_days_ago: Some(6),
        summary: "Own the services that move money for our customers: payment initiation, reconciliation and the \
                  ledger that ties them together.",
        score: Some(89),
        rationale: "Payments and ledger experience at Fernwood is a direct match, Rust and PostgreSQL too.",
        required: &["Rust", "PostgreSQL", "Kafka"],
        optional: &["AWS", "Observability"],
        next_action: "Technical interview Tuesday 14:00",
        contact: "Giulia F., Senior Recruiter",
        notes: "Stories to tell: the double-entry migration, the reconciliation incident and what we changed.",
        comments: &[(6, "Recruiter screen done, technical round booked.")],
        ..POSITION
    },
    PositionSeed {
        key: "ol-ledger",
        company: "Orchard Ledger",
        title: "Software Engineer, Ledger Core",
        location: "Milan, Italy",
        status: PositionStatus::Applied,
        seen_days_ago: 7,
        posted_days_ago: Some(8),
        applied_days_ago: Some(3),
        summary: "Work on the double-entry ledger at the centre of everything we do.",
        score: Some(81),
        rationale: "Ledger domain is a strength; Milan is on your list.",
        required: &["Rust", "PostgreSQL"],
        ..POSITION
    },
    PositionSeed {
        key: "ol-risk",
        company: "Orchard Ledger",
        title: "Risk Data Engineer",
        location: "Milan, Italy",
        status: PositionStatus::Rejected,
        seen_days_ago: 70,
        posted_days_ago: Some(71),
        applied_days_ago: Some(68),
        rejected_days_ago: Some(62),
        closed_days_ago: Some(55),
        summary: "Build the features our fraud and credit models use.",
        score: Some(59),
        rationale: "Data-heavy role with Spark; partial fit.",
        required: &["Python", "Spark"],
        ..POSITION
    },
    PositionSeed {
        key: "ol-ios",
        company: "Orchard Ledger",
        title: "iOS Engineer",
        location: "Milan, Italy",
        status: PositionStatus::NotInterested,
        seen_days_ago: 33,
        summary: "Build our mobile app for small business owners.",
        score: Some(36),
        rationale: "Mobile development is not on your CV.",
        required: &["Kotlin"],
        ..POSITION
    },
    PositionSeed {
        key: "ol-recon",
        company: "Orchard Ledger",
        title: "Backend Engineer, Reconciliation",
        seen_days_ago: 16,
        posted_days_ago: Some(17),
        closed_days_ago: Some(2),
        summary: "Match millions of bank transactions to invoices every night, and explain every mismatch.",
        score: Some(80),
        rationale: "Reconciliation is exactly what you did at Fernwood.",
        required: &["Python", "PostgreSQL"],
        optional: &["Kafka"],
        ..POSITION
    },
    // ------------------------------------------------------------------ Tidewater Bio (untested: manual)
    PositionSeed {
        key: "tb-bioinfo",
        company: "Tidewater Bio",
        title: "Bioinformatics Software Engineer",
        location: "Cambridge, UK",
        source: Source::Manual,
        seen_days_ago: 9,
        summary: "Turn our scientists' notebooks into robust pipelines.",
        score: Some(47),
        rationale: "Python is strong but there is no life-science background.",
        stale: true,
        required: &["Python"],
        optional: &["Docker"],
        ..POSITION
    },
    PositionSeed {
        key: "tb-platform",
        company: "Tidewater Bio",
        title: "Scientific Platform Engineer",
        location: "Cambridge, UK",
        source: Source::Manual,
        status: PositionStatus::Rejected,
        seen_days_ago: 34,
        applied_days_ago: Some(29),
        rejected_days_ago: Some(21),
        summary: "Run the platform behind our automated lab: scheduling, data capture and storage.",
        score: Some(64),
        rationale: "Platform skills fit; the lab-automation domain is new.",
        required: &["Python", "AWS"],
        optional: &["Kubernetes"],
        ..POSITION
    },
    // ------------------------------------------------------------------ Paperplane Studio (paused)
    PositionSeed {
        key: "ps-tools",
        company: "Paperplane Studio",
        title: "Tools Programmer",
        location: "Remote",
        seen_days_ago: 50,
        posted_days_ago: Some(52),
        closed_days_ago: Some(35),
        summary: "Build the level editor and asset pipeline for our next game.",
        score: Some(42),
        rationale: "Game tooling in C++: weak match.",
        required: &["C++"],
        optional: &["Python"],
        ..POSITION
    },
    // ------------------------------------------------------------------ Granite Peak Security
    PositionSeed {
        key: "gp-detection",
        company: "Granite Peak Security",
        title: "Security Engineer, Detection Platform",
        location: "Zurich, Switzerland",
        salary: "CHF 140k–165k",
        seen_days_ago: 4,
        posted_days_ago: Some(4),
        summary: "Build the streaming platform that turns endpoint events into detections within seconds.",
        score: Some(71),
        rationale: "Streaming backends fit; security background is light.",
        required: &["Kafka", "Go"],
        optional: &["Kubernetes"],
        ..POSITION
    },
    PositionSeed {
        key: "gp-go",
        company: "Granite Peak Security",
        title: "Senior Go Engineer",
        location: "Zurich, Switzerland",
        status: PositionStatus::Applied,
        seen_days_ago: 48,
        posted_days_ago: Some(49),
        applied_days_ago: Some(41),
        summary: "Build the APIs behind our management console.",
        score: Some(73),
        rationale: "Strong backend fit; Go is still a learning skill.",
        required: &["Go", "PostgreSQL"],
        optional: &["gRPC"],
        next_action: "No answer for five weeks: send a polite nudge",
        ..POSITION
    },
    PositionSeed {
        key: "gp-agent",
        company: "Granite Peak Security",
        title: "Rust Engineer, Endpoint Agent",
        status: PositionStatus::Interviewed,
        seen_days_ago: 60,
        posted_days_ago: Some(61),
        applied_days_ago: Some(55),
        interviewed_days_ago: Some(48),
        summary: "Work on the agent that runs on three million machines: tiny, fast and never crashing.",
        score: Some(87),
        rationale: "Rust systems programming is your strongest skill; remote EU.",
        required: &["Rust"],
        optional: &["C++", "CI/CD"],
        next_action: "Waiting for feedback from the final round",
        notes: "Final round was a deep dive on memory safety and a past incident.",
        ..POSITION
    },
    PositionSeed {
        key: "gp-android",
        company: "Granite Peak Security",
        title: "Android Engineer (Kotlin)",
        location: "Zurich, Switzerland",
        seen_days_ago: 7,
        summary: "Build our mobile threat defence app.",
        score: Some(39),
        rationale: "Mobile and Kotlin are outside your experience.",
        stale: true,
        required: &["Kotlin"],
        ..POSITION
    },
    // ------------------------------------------------------------------ Saffron Systems (no careers page)
    PositionSeed {
        key: "ss-founding",
        company: "Saffron Systems",
        title: "Founding Engineer",
        location: "Turin, Italy (hybrid)",
        source: Source::Manual,
        seen_days_ago: 8,
        summary: "Be one of the first five engineers and shape the product, the stack and the team.",
        score: Some(70),
        rationale: "Broad full-stack experience suits an early team; equity-heavy package.",
        required: &["TypeScript", "PostgreSQL"],
        optional: &["React", "AWS"],
        notes: "Referral from Jamie. Coffee chat with the CTO before applying.",
        next_action: "Coffee chat with the CTO",
        ..POSITION
    },
];

/// The capture the Chrome extension sent and `/scan` turned into a position (processed).
pub struct CaptureSeed {
    pub url: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub days_ago: i64,
}

pub const PENDING_CAPTURES: &[CaptureSeed] = &[
    CaptureSeed {
        url: "https://jobs.kestrel-maps.example/openings/senior-backend-engineer-4411",
        title: "Senior Backend Engineer – Kestrel Maps",
        text: "Kestrel Maps\n\nSenior Backend Engineer\nRemote (Europe)\n\nWe build offline-first maps for hikers \
               and rescue teams. You will own our tile server and sync API.\n\nRequirements\n- Rust or Go\n- \
               PostgreSQL / PostGIS\n- Experience running services on AWS\n",
        days_ago: 0,
    },
    CaptureSeed {
        url: "https://careers.tidewater-bio.example/openings/ml-engineer-protein-design",
        title: "ML Engineer, Protein Design | Tidewater Bio",
        text: "Tidewater Bio\n\nML Engineer, Protein Design\nCambridge, UK\n\nJoin the team training the models \
               behind our enzyme designs.\n\nYou have\n- Python and PyTorch\n- Experience with large training \
               runs\n",
        days_ago: 1,
    },
];

pub const PROCESSED_CAPTURE: CaptureSeed = CaptureSeed {
    url: "https://www.saffron-systems.example/jobs/senior-backend-engineer-rust",
    title: "Senior Backend Engineer (Rust) – Saffron Systems",
    text: "Saffron Systems\n\nSenior Backend Engineer (Rust)\nTurin, Italy or remote (Italy)\n\nOur scheduling \
           engine assigns 40,000 hospital shifts a week. Help us rewrite its core in Rust.\n",
    days_ago: 2,
};

/// The position `/scan` created from `PROCESSED_CAPTURE` (via `apply_capture`).
pub const CAPTURED_POSITION: PositionSeed = PositionSeed {
    key: "ss-rust",
    company: "Saffron Systems",
    title: "Senior Backend Engineer (Rust)",
    location: "Turin, Italy",
    source: Source::Extension,
    seen_days_ago: 2,
    summary: "Our scheduling engine assigns 40,000 hospital shifts a week. Help us rewrite its core in Rust.",
    score: Some(83),
    rationale: "Rust backend work in a small team; Turin is close to home.",
    required: &["Rust", "PostgreSQL"],
    optional: &["Docker"],
    ..POSITION
};

/// What `/prep` produced for a position (tailored CV, cover letter, answers, note).
pub struct PrepSeed {
    pub key: &'static str,
    pub days_ago: i64,
    /// Replaces the base CV's summary paragraph in the tailored CV.
    pub cv_summary: &'static str,
    pub cover_letter: &'static str,
    pub note: &'static str,
    pub answers: &'static [(&'static str, &'static str)],
    /// A later `/tailor` pass on the same CV (another revision).
    pub tailor: Option<(&'static str, &'static str)>,
}

pub const PREPS: &[PrepSeed] = &[
    PrepSeed {
        key: "nw-backend",
        days_ago: 1,
        cv_summary: "Backend engineer with eight years of experience building reliable event-driven systems in \
                     Rust and Python, most recently a fleet of payment services handling 2 million events a day.",
        cover_letter: "Dear Northwind Robotics team,\n\nI am applying for the Senior Backend Engineer role on the \
                       Fleet Platform. Dispatching missions to thousands of robots over unreliable networks is \
                       the kind of problem I enjoy most: at Fernwood Payments I built the event pipeline that \
                       kept 2 million daily transactions consistent through regional outages.\n\nI have written \
                       Rust in production for five years and PostgreSQL is my default database. Kubernetes is \
                       the one area where I would be learning on the job, and I have already started with a \
                       small homelab cluster.\n\nI would love to talk about how the fleet platform handles \
                       partial connectivity.\n\nBest regards,\nAlex Example",
        note: "CV: summary rewritten around event-driven Rust; moved the telemetry side project up. Check the \
               salary range before sending (they ask for expectations in the form).",
        answers: &[
            (
                "Why do you want to work at Northwind Robotics?",
                "Your fleet platform solves distributed-systems problems with physical consequences, and your \
                 engineering blog shows a team that cares about reliability the way I do.",
            ),
            (
                "Describe a system you built that had to tolerate network failures.",
                "At Fernwood I designed an outbox-based event pipeline that kept payment state consistent across \
                 two regions; it survived three regional outages without data loss.",
            ),
            ("Earliest start date?", "Three months after signing (notice period)."),
        ],
        tailor: None,
    },
    PrepSeed {
        key: "cl-platform",
        days_ago: 1,
        cv_summary: "Backend and platform engineer with eight years of experience; built the CI/CD and AWS \
                     foundations three product teams deploy on, with a strong interest in healthcare.",
        cover_letter: "Dear Copperleaf Health team,\n\nYour Platform Engineer opening caught my attention because \
                       it combines two things I care about: paved roads for engineers and software that matters \
                       to patients.\n\nAt Fernwood Payments I owned our deployment pipeline and AWS accounts for \
                       three product teams and cut the median deploy time from 40 to 8 minutes. I am currently \
                       learning Terraform and Go in a side project.\n\nKind regards,\nAlex Example",
        note: "CV: platform work moved to the top, Terraform listed as 'learning'. Cover letter mentions the \
               deploy-time numbers; double-check they match the CV.",
        answers: &[
            (
                "What does a good internal platform look like to you?",
                "One where the easy path is also the safe one: templates, sane defaults and observability built \
                 in, so product teams rarely need to think about infrastructure.",
            ),
            ("Do you need visa sponsorship for Germany?", "No, I am an EU citizen."),
        ],
        tailor: None,
    },
    PrepSeed {
        key: "bf-data",
        days_ago: 3,
        cv_summary: "Backend engineer with eight years of experience in data-intensive systems: Kafka pipelines, \
                     PostgreSQL at scale and AWS, processing 2 million payment events a day.",
        cover_letter: "Dear Bluefin Analytics team,\n\nI would like to apply for the Senior Data Platform Engineer \
                       role. Moving billions of events from Kafka into a query engine, cheaper every quarter, is \
                       very close to what I did at Fernwood Payments, where I rebuilt our ingestion layer and \
                       halved its cost.\n\nHybrid work in Amsterdam suits me well.\n\nBest,\nAlex Example",
        note: "CV: emphasised Kafka and cost work. Spark is only 'nice to have': not claimed on the CV.",
        answers: &[
            (
                "Tell us about a time you reduced infrastructure cost.",
                "I moved our event ingestion from per-message Lambda invocations to batched consumers on ECS, \
                 halving the monthly bill without changing latency targets.",
            ),
            (
                "Are you able to work from Amsterdam two days a week?",
                "Yes, I am planning to relocate.",
            ),
            (
                "Salary expectations?",
                "€95k–€105k base, depending on the full package.",
            ),
        ],
        tailor: None,
    },
    PrepSeed {
        key: "ol-recon",
        days_ago: 5,
        cv_summary: "Backend engineer with eight years of experience in payments, including the nightly \
                     reconciliation of millions of bank transactions at Fernwood Payments.",
        cover_letter: "Dear Orchard Ledger team,\n\nReconciliation is the part of payments I know best: at \
                       Fernwood I rebuilt the nightly matching job and the tooling that explains every \
                       mismatch to the finance team.\n\nBest regards,\nAlex Example",
        note: "Posting closed two days ago: check with the recruiter (Giulia) whether it is still open before \
               sending.",
        answers: &[(
            "How would you handle a reconciliation mismatch reported by a customer?",
            "Trace it through the ledger entries to the source transaction, fix the data with a compensating \
             entry, and add the case to the matching rules so it cannot recur silently.",
        )],
        tailor: None,
    },
    PrepSeed {
        key: "ol-payments",
        days_ago: 19,
        cv_summary: "Backend engineer with eight years of experience in payments: ledgers, reconciliation and \
                     the Rust services that move money for 40,000 merchants.",
        cover_letter: "Dear Orchard Ledger team,\n\nI am applying for the Senior Backend Engineer role in \
                       Payments. For the last four years at Fernwood Payments I have built and operated the \
                       services that initiate, reconcile and ledger payments for 40,000 merchants, mostly in \
                       Rust with PostgreSQL.\n\nI led our migration to a double-entry ledger and would bring that \
                       experience to your team.\n\nBest regards,\nAlex Example",
        note: "Strong match. CV tailored around the ledger migration; cover letter names the merchant numbers.",
        answers: &[
            (
                "Why Orchard Ledger?",
                "You serve the small businesses I built for at Fernwood, and your ledger-first architecture is \
                 the one I would choose.",
            ),
            ("Notice period?", "Three months."),
        ],
        tailor: Some((
            "Backend engineer with eight years of experience in payments: led the migration to a double-entry \
             ledger and built the Rust services that move money for 40,000 merchants, with Kafka for events.",
            "emphasised the ledger migration and Kafka",
        )),
    },
];

pub const SAVED_ANSWERS: &[(&str, &str)] = &[
    (
        "What are your salary expectations?",
        "Between €90k and €110k base depending on the role, location and the rest of the package.",
    ),
    ("What is your notice period?", "Three months."),
    (
        "Do you require visa sponsorship?",
        "No. I am an EU citizen and can work anywhere in the EU; for the UK or Switzerland I would need a permit.",
    ),
    (
        "Are you willing to relocate?",
        "Yes, within Europe: Amsterdam, Berlin, Copenhagen or Milan in particular.",
    ),
    (
        "How did you hear about us?",
        "Through your engineering blog and the job tracker I use to follow companies I like.",
    ),
];

/// One company's result in a scan run.
pub struct SnapshotSeed {
    pub company: &'static str,
    pub status: SnapshotStatus,
    pub found: i32,
    pub kept: i32,
    pub new: i32,
    pub error: &'static str,
}

const fn auto(company: &'static str, found: i32, kept: i32, new: i32) -> SnapshotSeed {
    SnapshotSeed {
        company,
        status: SnapshotStatus::Auto,
        found,
        kept,
        new,
        error: "",
    }
}

const fn page(company: &'static str, status: SnapshotStatus, found: i32, kept: i32, new: i32) -> SnapshotSeed {
    SnapshotSeed {
        company,
        status,
        found,
        kept,
        new,
        error: "",
    }
}

/// (days ago, snapshots): one scan per day, oldest first.
pub const SCANS: &[(i64, &[SnapshotSeed])] = &[
    (
        2,
        &[
            auto("Northwind Robotics", 18, 5, 0),
            auto("Bluefin Analytics", 11, 3, 0),
            auto("Copperleaf Health", 9, 4, 0),
            auto("Halcyon Grid", 7, 3, 0),
            auto("Quillstone Labs", 14, 3, 0),
            auto("Orchard Ledger", 12, 5, 1),
            auto("Granite Peak Security", 16, 5, 0),
            page("Lumen & Loom", SnapshotStatus::Legible, 6, 3, 1),
            page("Meridian Freight", SnapshotStatus::Illegible, 0, 0, 0),
        ],
    ),
    (
        1,
        &[
            auto("Northwind Robotics", 18, 5, 0),
            auto("Bluefin Analytics", 11, 3, 0),
            auto("Copperleaf Health", 10, 4, 0),
            auto("Halcyon Grid", 7, 3, 0),
            auto("Quillstone Labs", 15, 3, 1),
            auto("Orchard Ledger", 12, 5, 0),
            auto("Granite Peak Security", 16, 5, 0),
            page("Lumen & Loom", SnapshotStatus::Superseded, 0, 0, 0),
        ],
    ),
    (
        0,
        &[
            auto("Northwind Robotics", 18, 5, 0),
            auto("Bluefin Analytics", 11, 3, 0),
            auto("Copperleaf Health", 11, 5, 1),
            auto("Quillstone Labs", 15, 3, 0),
            auto("Orchard Ledger", 11, 4, 0),
            auto("Granite Peak Security", 16, 5, 0),
            page("Lumen & Loom", SnapshotStatus::NeedsReview, 0, 0, 0),
            SnapshotSeed {
                company: "Halcyon Grid",
                status: SnapshotStatus::Error,
                found: 0,
                kept: 0,
                new: 0,
                error: "HTTP 503 Service Unavailable from https://careers.halcyon-grid.example/jobs (retried 3 times)",
            },
        ],
    ),
];

/// Text of saved careers pages (snapshots that are not `auto`).
pub fn page_text(company: &str) -> String {
    match company {
        "Meridian Freight" => "Meridian Freight – Careers\n\nWe use cookies. [Accept all](#) [Settings](#)\n\nOur \
                               open positions are loading...\n"
            .into(),
        _ => format!(
            "{company} – Careers\n\nJoin us in Lisbon or remotely.\n\nOpen roles\n\n\
             [Senior Frontend Engineer, Canvas](https://careers.lumen-and-loom.example/jobs/canvas) – Lisbon\n\
             [Design Engineer](https://careers.lumen-and-loom.example/jobs/design-engineer) – Remote\n\
             [Backend Engineer, Collaboration](https://careers.lumen-and-loom.example/jobs/collaboration) – Lisbon\n"
        ),
    }
}

pub const PREFERENCES: &str = "Senior backend or platform roles. Remote within the EU, or on-site/hybrid in \
Amsterdam, Berlin, Copenhagen or Milan. Salary floor €85k (or local equivalent). Prefer product companies of \
50–500 people in fintech, health, energy or developer tools. No pure on-call/SRE roles, no mobile.";

pub const PROJECTS: &str = "- **tidepool** (Rust, open source): a small time-series store for robot and IoT \
telemetry; 900 GitHub stars, used by two companies in production.\n- **evalkit** (Python): a harness for \
comparing LLM answers against reference sets, built while learning about evaluations.\n- **homelab**: a \
three-node Kubernetes cluster managed with Terraform, where I practise platform work.\n";

pub const FILTER_LOCATIONS: &[&str] = &[
    "Remote",
    "Europe",
    "Amsterdam",
    "Berlin",
    "Copenhagen",
    "Milan",
    "Turin",
];
pub const FILTER_KEYWORDS: &[&str] = &["engineer", "developer", "backend", "platform", "data"];
pub const FILTER_EXCLUDE_KEYWORDS: &[&str] = &["intern", "principal", "sales", "account executive"];
pub const FILTER_EXCLUDE_LOCATIONS: &[&str] = &["San Francisco", "New York", "Singapore"];

pub const APPLICATION_FIELDS: &[(&str, &str)] = &[
    ("first_name", "Alex"),
    ("last_name", "Example"),
    ("email", "alex@example.com"),
    ("phone", "+39 000 000 0000"),
    ("city", "Turin"),
    ("country", "Italy"),
    ("linkedin", "https://www.linkedin.example/in/alex-example"),
    ("github", "https://code.example/alex-example"),
    ("website", "https://alex.example"),
    ("current_company", "Fernwood Payments"),
    ("current_title", "Senior Backend Engineer"),
];

/// The structured profile `/profile` would write for the base CV.
pub fn profile_data() -> serde_json::Value {
    serde_json::json!({
        "name": "Alex Example",
        "email": "alex@example.com",
        "headline": "Senior backend engineer: payments, event-driven systems, Rust and Python",
        "location": "Turin, Italy",
        "years_experience": 8,
        "seniority": "senior",
        "roles_held": ["Senior Backend Engineer", "Backend Engineer", "Software Engineer"],
        "languages_programming": {
            "expert": ["Rust", "Python"],
            "proficient": ["TypeScript", "SQL"],
            "familiar": ["Go"]
        },
        "frameworks_tools": ["PostgreSQL", "Kafka", "Redis", "Docker", "AWS", "React", "GitHub Actions"],
        "domains": ["payments", "fintech", "event-driven systems", "developer tooling"],
        "strengths": [
            "Designing reliable event-driven backends",
            "Payments, ledgers and reconciliation",
            "Performance work in Rust",
            "Pragmatic CI/CD and AWS foundations"
        ],
        "experience": [
            {
                "company": "Fernwood Payments",
                "title": "Senior Backend Engineer",
                "period": "2021-present",
                "highlights": [
                    "Led the migration to a double-entry ledger for 40,000 merchants",
                    "Built the Kafka event pipeline processing 2 million events a day",
                    "Cut median deploy time from 40 to 8 minutes"
                ]
            },
            {
                "company": "Brightline Logistics",
                "title": "Backend Engineer",
                "period": "2018-2021",
                "highlights": ["Route-planning APIs in Python and PostgreSQL", "Introduced Rust for the pricing engine"]
            },
            {
                "company": "Studio Acorn",
                "title": "Software Engineer",
                "period": "2016-2018",
                "highlights": ["Full-stack work on client projects with TypeScript and React"]
            }
        ],
        "education": [
            {"degree": "MSc Computer Engineering", "institution": "Example Polytechnic", "year": 2016}
        ],
        "spoken_languages": ["Italian (native)", "English (fluent)", "German (basic)"],
        "work_authorization": "EU citizen",
        "ideal_roles": ["Senior Backend Engineer", "Platform Engineer", "Payments Engineer"],
        "gaps_or_risks": ["No formal people management", "Little Kubernetes in production", "No mobile"]
    })
}

pub const BASE_SUMMARY_V1: &str = "Backend engineer with seven years of experience building web services in \
Python and Rust.";
pub const BASE_SUMMARY: &str = "Backend engineer with eight years of experience building reliable payment and \
event-driven systems in Rust and Python.";

/// The base CV: plain `article`, no packages beyond `geometry`, fictional person. `with_project` adds the
/// open-source project section (a later revision).
pub fn base_cv(summary: &str, with_project: bool) -> String {
    let projects = if with_project {
        "\\section*{Projects}\n\\textbf{tidepool} (Rust, open source): a time-series store for telemetry, \
         900 stars, used in production by two companies.\n\n"
    } else {
        ""
    };
    format!(
        "\\documentclass[11pt,a4paper]{{article}}\n\
         \\usepackage[margin=2cm]{{geometry}}\n\
         \\pagestyle{{empty}}\n\
         \\setlength{{\\parindent}}{{0pt}}\n\
         \\begin{{document}}\n\n\
         {{\\LARGE\\textbf{{Alex Example}}}}\\\\[2pt]\n\
         Turin, Italy \\quad alex@example.com \\quad alex.example\n\n\
         \\section*{{Summary}}\n\
         {summary}\n\n\
         \\section*{{Experience}}\n\
         \\textbf{{Senior Backend Engineer}}, Fernwood Payments \\hfill 2021--present\n\
         \\begin{{itemize}}\n\
         \\item Led the migration to a double-entry ledger for 40,000 merchants.\n\
         \\item Built the Kafka event pipeline processing 2 million events a day.\n\
         \\item Cut median deploy time from 40 to 8 minutes with a new CI/CD pipeline on AWS.\n\
         \\end{{itemize}}\n\
         \\textbf{{Backend Engineer}}, Brightline Logistics \\hfill 2018--2021\n\
         \\begin{{itemize}}\n\
         \\item Route-planning APIs in Python and PostgreSQL.\n\
         \\item Introduced Rust for the pricing engine (10x faster quotes).\n\
         \\end{{itemize}}\n\
         \\textbf{{Software Engineer}}, Studio Acorn \\hfill 2016--2018\n\
         \\begin{{itemize}}\n\
         \\item Full-stack client projects with TypeScript and React.\n\
         \\end{{itemize}}\n\n\
         {projects}\
         \\section*{{Skills}}\n\
         Rust, Python, TypeScript, SQL; PostgreSQL, Kafka, Redis; Docker, AWS, GitHub Actions; learning Go and \
         Kubernetes.\n\n\
         \\section*{{Education}}\n\
         MSc Computer Engineering, Example Polytechnic, 2016\n\n\
         \\end{{document}}\n"
    )
}
