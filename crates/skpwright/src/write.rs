//! Writing a model (design D5): the options, the notes and the one
//! crate-private function that makes the inner document from a model and
//! options, which `Model::to_bytes` and the stable `Document::from_model`
//! both go through.

use crate::{Container, Error, RawModel, Release, WriteEnv};

/// What a write takes: the release to write and, optionally, the save
/// time and seed.
#[derive(Debug, Clone)]
pub struct WriteOptions {
    release: Release,
    env: Option<WriteEnv>,
    unchecked: bool,
}

impl WriteOptions {
    /// Options that write [`Release::LATEST`] with the system clock and a
    /// fresh seed, taken when the write runs and not when the options are
    /// made. On `wasm32-unknown-unknown` the system env has time 0 and a
    /// counter seed, so a wasm caller should pass an env
    /// ([`env`](Self::env)).
    pub fn new() -> WriteOptions {
        WriteOptions {
            release: Release::LATEST,
            env: None,
            unchecked: false,
        }
    }

    /// Write a file of `release`.
    pub fn release(mut self, release: Release) -> WriteOptions {
        self.release = release;
        self
    }

    /// Take the save time and seed from `env`: the same model, release and
    /// `env` give the same bytes.
    pub fn env(mut self, env: WriteEnv) -> WriteOptions {
        self.env = Some(env);
        self
    }

    /// Write the model without the check of
    /// [`Model::validate`](crate::Model::validate): no finding stops the
    /// write and none adds a note. The writer still refuses what it cannot
    /// write.
    pub fn unchecked(mut self) -> WriteOptions {
        self.unchecked = true;
        self
    }

    pub(crate) fn is_unchecked(&self) -> bool {
        self.unchecked
    }

    pub(crate) fn target(&self) -> Release {
        self.release
    }

    /// The env of this write: the one set, else the system's, read now.
    pub(crate) fn resolved_env(&self) -> WriteEnv {
        self.env.unwrap_or_else(WriteEnv::system)
    }
}

impl Default for WriteOptions {
    fn default() -> WriteOptions {
        WriteOptions::new()
    }
}

/// What a write could not hold or left out, as a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    message: String,
}

impl Note {
    pub(crate) fn new(message: impl Into<String>) -> Note {
        Note {
            message: message.into(),
        }
    }

    /// The note's text.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// The bytes of a written file and the notes of what it leaves out.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct Written {
    /// The file.
    pub bytes: Vec<u8>,
    /// What the release could not hold, in the order the writer found it.
    pub notes: Vec<Note>,
}

/// The inner document a write makes, of either container, and the notes
/// the inner document does not hold.
#[derive(Debug, Clone)]
pub(crate) struct Built {
    pub(crate) inner: Inner,
    pub(crate) extra_notes: Vec<String>,
    /// Notes that follow the inner document's: those of the findings.
    pub(crate) late_notes: Vec<Note>,
    /// The env the document was built under; `None` for one that was
    /// opened from bytes.
    env: Option<WriteEnv>,
}

#[derive(Debug, Clone)]
pub(crate) enum Inner {
    Stream(crate::stream_doc::StreamDocument),
    Archive(crate::archive_doc::ArchiveDocument),
}

/// The document of `model` for the release and env of `options`. Both
/// writers read the env while they build the document and not when they
/// write its bytes.
pub(crate) fn document_from_model(
    model: &RawModel,
    options: &WriteOptions,
) -> Result<Built, Error> {
    let release = options.target();
    let env = options.resolved_env();
    if release.container() == Container::Archive {
        let doc = crate::env::with_env(env, || {
            crate::archive_doc::ArchiveDocument::from_model_for(
                model,
                crate::ArchiveTarget::Release(release),
            )
        })?;
        return Ok(Built {
            inner: Inner::Archive(doc),
            extra_notes: Vec::new(),
            late_notes: Vec::new(),
            env: Some(env),
        });
    }
    let doc = crate::stream_doc::StreamDocument::from_model_with(model, release, env)?;
    let mut extra_notes = Vec::new();
    // Slot ids of a release without ids are not ids SketchUp saved, and a
    // model without any has none to lose.
    let source_has_ids = model
        .release()
        .is_none_or(|r| r.container() == Container::Archive || r.has_pids())
        && model.max_pid() > 0;
    if !release.has_pids() && source_has_ids {
        extra_notes.push(format!(
            "persistent ids are not stored by release {}; SketchUp assigns new ones",
            release.number()
        ));
    }
    Ok(Built {
        inner: Inner::Stream(doc),
        extra_notes,
        late_notes: Vec::new(),
        env: Some(env),
    })
}

impl Built {
    /// A document opened from bytes: nothing was built, so no extra notes
    /// and no env.
    pub(crate) fn opened(inner: Inner) -> Built {
        Built {
            inner,
            extra_notes: Vec::new(),
            late_notes: Vec::new(),
            env: None,
        }
    }

    /// The file's bytes. The archive's are taken under the env it was
    /// built with, as the old `to_archive_with` did; the archive writer
    /// does not read the env at this point, so this changes no byte.
    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        match (&self.inner, self.env) {
            (Inner::Stream(d), _) => Ok(d.write()),
            (Inner::Archive(d), Some(env)) => crate::env::with_env(env, || d.write()),
            (Inner::Archive(d), None) => d.write(),
        }
    }

    /// The extra notes first, then the inner document's, then the late ones.
    pub(crate) fn notes(&self) -> Vec<Note> {
        let inner: &[String] = match &self.inner {
            Inner::Stream(d) => d.notes(),
            Inner::Archive(d) => d.notes(),
        };
        self.extra_notes
            .iter()
            .chain(inner)
            .map(|n| Note::new(n.clone()))
            .chain(self.late_notes.iter().cloned())
            .collect()
    }
}
