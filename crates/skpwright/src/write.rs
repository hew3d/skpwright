//! Writing a model (design D5): the options and the one
//! crate-private function that makes the inner document from a model and
//! options, which `Model::to_bytes` and the stable `Document::from_model`
//! both go through.

use crate::{
    Build, Capability, Container, Error, Note, NoteKind, RawModel, Release, Subject, WriteEnv,
};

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

    /// Write a file of `release`. A release names one build, except for a
    /// model read from a 2021 to 2027 file of that same release: it is
    /// written as the file's own build, unless that build has no place for
    /// something the model holds and the release's build has.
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
    pub(crate) extra_notes: Vec<Note>,
    /// Notes that follow the inner document's: those of the findings.
    pub(crate) late_notes: Vec<Note>,
    /// The env the document was built under; `None` for one that was
    /// opened from bytes.
    env: Option<WriteEnv>,
    /// The caller's handle for the subject of a note of a renumbered id,
    /// which after an edit is not the one a writer works out.
    pub(crate) renumbered: Option<Subject>,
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
        let target = archive_target(model, release);
        let doc = crate::env::with_env(env, || {
            crate::archive_doc::ArchiveDocument::from_model_for(model, target)
        })?;
        return Ok(Built {
            inner: Inner::Archive(doc),
            extra_notes: Vec::new(),
            late_notes: Vec::new(),
            env: Some(env),
            renumbered: None,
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
        extra_notes.push(Note::new(
            NoteKind::ReleaseLacks(Capability::PersistentIds),
            format!(
                "persistent ids are not stored by release {}; SketchUp assigns new ones",
                release.number()
            ),
        ));
    }
    Ok(Built {
        inner: Inner::Stream(doc),
        extra_notes,
        late_notes: Vec::new(),
        env: Some(env),
        renumbered: None,
    })
}

/// The row a release names for `model` (§16.27): the build of the file the
/// model was read from, where that file is of the release, else the
/// release's public row. A build the table does not list takes the row
/// [`Build::of_unlisted`] gives. The public row is taken too where it has a
/// place for something of the model that the file's own has not, and drops
/// nothing the file's own row keeps.
fn archive_target(model: &RawModel, release: Release) -> crate::ArchiveTarget {
    let public_target = crate::ArchiveTarget::Release(release);
    let own = Build::of_model(model).or_else(|| Build::of_unlisted(model));
    let (Some(own), Some(public)) = (own, Build::of_release(release)) else {
        return public_target;
    };
    if own == public {
        return crate::ArchiveTarget::Build(own);
    }
    let (own_row, public_row) = (own.row(), public.row());
    let holds_more = crate::archive_build_features::row_holds_more;
    if own_row.major_minor().0 != public_row.major_minor().0
        || (holds_more(model, public_row, own_row)
            && !holds_more(model, own_row, public_row)
            && model.carried.own_row_display_count(model) == 0
            && !model.carried.values.needs_own_row(model, public_row))
    {
        return public_target;
    }
    crate::ArchiveTarget::Build(own)
}

impl Built {
    /// A document opened from bytes: nothing was built, so no extra notes
    /// and no env.
    #[cfg_attr(
        not(test),
        deny(
            clippy::indexing_slicing,
            clippy::arithmetic_side_effects,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::string_slice
        )
    )]
    pub(crate) fn opened(inner: Inner) -> Built {
        Built {
            inner,
            extra_notes: Vec::new(),
            late_notes: Vec::new(),
            env: None,
            renumbered: None,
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
        let inner: &[Note] = match &self.inner {
            Inner::Stream(d) => d.notes(),
            Inner::Archive(d) => d.notes(),
        };
        let mut notes: Vec<Note> = self
            .extra_notes
            .iter()
            .chain(inner)
            .chain(self.late_notes.iter())
            .cloned()
            .collect();
        if let Some(subject) = self.renumbered {
            crate::ids::name_renumbered(&mut notes, subject);
        }
        notes
    }
}
