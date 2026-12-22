import type { Section } from './places';

/** Sections in tab order, by family; the filter box says what it does in each. */
export const sectionGroups: { id: Section; label: string; hint: string; filter: string }[][] = [
  [
    {
      id: 'explorer',
      label: 'Explorer',
      hint: 'Folders and archives of the game, file by file',
      filter: 'Filter this list',
    },
  ],
  [
    { id: 'vehicles', label: 'Vehicles', hint: 'Every vehicle: data, handling, 3D', filter: 'Filter vehicles' },
    {
      id: 'characters',
      label: 'Characters',
      hint: 'People, animals and ped models in 3D, and the outfit editor',
      filter: 'Filter characters',
    },
    { id: 'clothes', label: 'Clothes', hint: 'Garments, tried on a mannequin', filter: 'Filter clothes' },
    { id: 'weapons', label: 'Weapons', hint: 'Weapons built from their parts', filter: 'Filter weapons' },
  ],
  [
    {
      id: 'animations',
      label: 'Animations',
      hint: 'Clips, played on a character',
      filter: 'Filter clip dictionaries',
    },
    {
      id: 'cutscenes',
      label: 'Cutscenes',
      hint: 'Scenes of the story, their cast and cameras',
      filter: 'Filter scenes, cast or models',
    },
    { id: 'audio', label: 'Audio', hint: 'Sound banks, played and saved', filter: 'Filter banks by id or name' },
    { id: 'text', label: 'Text', hint: "The game's English strings", filter: 'Search the text or a label hash' },
    {
      id: 'shaders',
      label: 'Shaders',
      hint: 'Material shaders: textures, constants, passes',
      filter: 'Filter effects by name or hash',
    },
  ],
  [
    {
      id: 'map',
      label: 'Map',
      hint: 'Everything the map places, from above and in 3D',
      filter: 'Light up a model on the map',
    },
    {
      id: 'lods',
      label: 'LODs',
      hint: 'Distant models and named members inside grouped resources',
      filter: 'Search LOD model names',
    },
    { id: 'interiors', label: 'Interiors', hint: 'Insides of buildings', filter: 'Filter interiors' },
  ],
  [
    {
      id: 'mining',
      label: 'Mining',
      hint: 'What archives hold, what nothing places, what an update changed',
      filter: 'Filter by name or archive',
    },
  ],
];

sectionGroups.push([
  {
    id: 'mods',
    label: 'Mod Viewer',
    hint: 'Preview your imported assets and texture replacements',
    filter: 'Filter imported mods',
  },
]);
export const sections = sectionGroups.flat();

/** The key that opens a section: Ctrl and its rank (0 for the tenth, none after). */
export function sectionKey(index: number): string | null {
  if (index < 9) return `Ctrl+${index + 1}`;
  return index === 9 ? 'Ctrl+0' : null;
}

export function sectionInfo(id: Section) {
  const info = sections.find((section) => section.id === id);
  if (!info) throw new Error(`unknown section ${id}`);
  return info;
}
