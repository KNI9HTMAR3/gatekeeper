// The tab with the spaces. With only one there is nothing to choose.
function showSpaces({ spaces }) {
  $('spaces-tab').hidden = spaces.length < 2;
  const rows = spaces.map(({ id, name, glyph, color, isOn }) => {
    const icon = make('span', 'icon glyph', glyph);
    icon.style.color = color;
    const onChoose = () => save({ type: 'space', key: id });
    return pick({ id: `space ${id}`, isChosen: isOn, onChoose }, icon, make('span', 'name', name));
  });
  $('all-spaces').replaceChildren(...rows);
}
