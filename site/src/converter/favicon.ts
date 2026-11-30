// A browser may fetch the page's icon after the load event, which is after the
// converter has said that nothing more will be loaded. The icon is therefore
// repointed at a Blob of the logo that is built into the script. This must run
// synchronously while the page loads: a browser that asks for the icon once the
// page has loaded then sees the Blob URL, which needs no request. The policy
// allows it as an image (img-src blob:). The link in the markup still serves
// the other pages, and this one without JavaScript.

import logo from '../../public/brand/logo.svg?raw';

/** Takes the page's icon off the network. The URL lives as long as the page. */
export function holdIcon(): void {
  const link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (link) link.href = URL.createObjectURL(new Blob([logo], { type: link.type }));
}
