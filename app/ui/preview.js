// The card above a text with a link: a picture, a title and a few words of the page, as in
// WhatsApp. The app of whoever sent it put them into the message, so nothing is asked of the
// network for it. All of it is the sender's word, except where the link goes: the card stands
// only above a text in which that address is a link, opens the same as that, and names its
// server by itself. Of a long one the end stays, which says whose it is.
// Loaded after links.js and before app.js, whose functions it uses.
//
//   preview(m, text)   the card for a message, or null
'use strict';

const preview = (() => {
  // A picture as wide as the card, if it is made for that; anything else is a square at the left.
  const wide = ({ w, h }) => w >= 300 && w >= h * 1.2 && w <= h * 3;
  const serverOf = (address) => /^(?:https?:\/\/)?(?:www\.)?([^/?#:]+)/i.exec(address)[1].toLowerCase();

  const endOf = (s) => (s.length > 36 ? '…' + s.slice(-35) : s);

  return (m, text) => {
    const own = m.link && links.find(m.link.at)[0], one = own && links.find(text).find((x) => x.opens === own.opens);
    if (!one || one.opens.startsWith('mailto:')) return null;
    const stands = text.slice(one.from, one.to), { title, about, picture } = m.link;
    const img = picture && el('img', { class: 'view', src: 'media://localhost/link/' + encodeURIComponent(m.id), alt: '' });
    const card = el('a', { class: 'preview' + (img && wide(m.link) ? ' wide' : ''), role: 'link', tabindex: '0', 'data-opens': one.opens, 'data-stands': stands, 'aria-label': [title || about, serverOf(stands)].filter(Boolean).join(', ') }, img,
      el('span', { class: 'lines' }, title && el('span', { class: 'title', text: title }), about && el('span', { class: 'about', text: about }), el('span', { class: 'server' }, el('span', { text: endOf(serverOf(stands)) }))));
    // Its room is there before it is. If it doesn't come, the words do without it.
    img?.addEventListener('error', () => inPlace(card, () => img.remove()));
    return card;
  };
})();
