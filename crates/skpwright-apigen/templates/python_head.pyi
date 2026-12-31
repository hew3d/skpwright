import os
from collections.abc import Sequence
from typing import Any, Final, Literal, TypeAlias, final

from skpwright import (
    # MODULES
)
from skpwright._types import (
    # TYPES
)

_Source: TypeAlias = str | os.PathLike[str] | bytes

__version__: Final[str]
TARGETS: Final[tuple[str, ...]]
"""The name of every release a file can be written for, oldest first."""

class Error(Exception):
    """A library failure, or bytes that are not a SketchUp file."""

    kind: str
    """The kind of the failure, such as ``no_such_entity`` or ``limit``."""

@final
class FileInfo:
    """What a file says it is."""

    @property
    def container(self) -> Literal["stream", "archive"] | None:
        """``None`` for a model not read from a file."""

    @property
    def target(self) -> str | None:
        """The release the file names itself as, if it is a known one."""

    @property
    def version(self) -> str | None:
        """The file's version string; ``None`` for a model not read from a file."""

    @property
    def revision(self) -> int | None:
        """The model revision; the archive container only."""

def open(source: _Source, options: ReadOptions | None = None) -> Model:
    """Parse a file, given as a path or as its bytes."""

def inspect(source: _Source, options: ReadOptions | None = None) -> FileInfo:
    """Identify a file without building a model."""

def convert(
    source: _Source,
    dest: str | os.PathLike[str],
    to: str,
    *,
    force: bool = False,
) -> list[str]:
    """Write `source` to `dest` for the release `to`; the notes."""

@final
class Model:
    """A SketchUp model: parsed by `open`, loaded from JSON or built in code."""

    @property
    def info(self) -> FileInfo: ...
    def default_target(self) -> str:
        """The target a model is written for by default: "2027", whatever the file."""

    def thumbnail(self) -> bytes | None:
        """The stored thumbnail, else the stored preview image."""

    def to_json(self) -> str:
        """The model as JSON text, which `from_json` loads."""

    def to_json_bytes(self) -> bytes:
        """`to_json` as UTF-8 bytes."""

    def mesh_json(self) -> str: ...
    def convert(self, to: str) -> tuple[bytes, list[str]]:
        """The file written for the release `to`, and the notes."""

    def save(
        self, path: str | os.PathLike[str], to: str, *, force: bool = False
    ) -> list[str]:
        """Write the model to `path` for the release `to`; the notes."""

