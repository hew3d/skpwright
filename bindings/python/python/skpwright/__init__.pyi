import os
from typing import Final, Literal, TypeAlias, final

__all__ = [
    "TARGETS",
    "Error",
    "FileInfo",
    "Model",
    "__version__",
    "convert",
    "inspect",
    "open",
]

_Source: TypeAlias = str | os.PathLike[str] | bytes

__version__: Final[str]
TARGETS: Final[tuple[str, ...]]
"""The name of every release a file can be written for, oldest first."""

class Error(Exception):
    """A library failure, or bytes that are not a SketchUp file."""

@final
class FileInfo:
    """What a file says it is."""

    @property
    def container(self) -> Literal["stream", "archive"]: ...
    @property
    def target(self) -> str | None:
        """The release the file names itself as, if it is a known one."""

    @property
    def version(self) -> str:
        """The file's version string."""

    @property
    def revision(self) -> int | None:
        """The model revision; the archive container only."""

@final
class Model:
    """A parsed file. Made by `open`."""

    @property
    def info(self) -> FileInfo: ...
    def default_target(self) -> str:
        """The target a model is written for by default: "2027", whatever the file."""
    def thumbnail(self) -> bytes | None:
        """The stored thumbnail, else the stored preview image."""

    def to_json(self) -> str: ...
    def mesh_json(self) -> str: ...
    def convert(self, to: str) -> tuple[bytes, list[str]]:
        """The file written for the release `to`, and the notes."""

    def save(
        self, path: str | os.PathLike[str], to: str, *, force: bool = False
    ) -> list[str]:
        """Write the model to `path` for the release `to`; the notes."""

def open(source: _Source) -> Model:
    """Parse a file, given as a path or as its bytes."""

def inspect(source: _Source) -> FileInfo:
    """Identify a file without building a model."""

def convert(
    source: _Source,
    dest: str | os.PathLike[str],
    to: str,
    *,
    force: bool = False,
) -> list[str]:
    """Write `source` to `dest` for the release `to`; the notes."""
