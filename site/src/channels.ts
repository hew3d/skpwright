// Which install channels a page shows: the flags of config.channels decide.
// The home page shows one command per system, the first live tool channel in
// the order of preference below; the library lines follow the same flags.

import { config, type Channel, type Os } from './config';
import type { LibraryText } from './content/site';

/** The order in which the front page prefers a tool channel, per system. */
const preference: Record<Os, readonly Channel['id'][]> = {
  macos: ['homebrew', 'binstall', 'crates'],
  windows: ['winget', 'scoop', 'binstall', 'crates'],
  linux: ['binstall', 'homebrew', 'crates'],
};

/**
 * The commands that install a library; undefined when it has no live channel.
 * They are the channel's own, except where the channel's commands install the
 * tool: crates.io, where the library's line is in the content.
 */
export function libraryInstallCommands(
  library: LibraryText,
): readonly string[] | undefined {
  const channel = config.channels.find((c) => c.id === library.channel && c.live);
  if (!channel) return undefined;
  if (channel.installs !== 'tool') return channel.commands;
  return library.installLine === null ? undefined : [library.installLine];
}

/** The first live tool channel for a system, in the order of preference. */
export function firstLiveToolChannel(os: Os): Channel | undefined {
  for (const id of preference[os]) {
    const channel = config.channels.find(
      (c) => c.id === id && c.installs === 'tool' && c.live && c.os.includes(os),
    );
    if (channel) return channel;
  }
  return undefined;
}

/** Every live tool channel for a system, in the order of config.channels. */
export function liveToolChannels(os: Os): Channel[] {
  return config.channels.filter(
    (c) => c.installs === 'tool' && c.live && c.os.includes(os),
  );
}
