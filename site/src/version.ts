// The library version, read from the workspace manifest when the site is
// built.
import manifest from '../../Cargo.toml?raw';

const found = /^\[workspace\.package\][^[]*?^version\s*=\s*"([^"]+)"/m.exec(manifest);
if (!found?.[1]) {
  throw new Error('the workspace Cargo.toml names no [workspace.package] version');
}

export const libraryVersion: string = found[1];
