import type { Entry } from './fs';
import type { FoundModel } from './model';

/** Keep the actual container offset separate from the unique key of a member row. */
export function mergeModelMembers(resources: Entry[], models: FoundModel[]): Entry[] {
  const entries = [...resources];
  const known = new Set(entries.map((entry) => entry.path));
  for (const model of models) {
    if (!model.member) continue;
    const key = model.entry.path + '@member=' + encodeURIComponent(model.member);
    if (known.has(key)) continue;
    known.add(key);
    entries.push({
      ...model.entry,
      path: key,
      resourcePath: model.entry.path,
      modelMember: model.member,
      modelContainer: model.container ?? undefined,
    });
  }
  return entries;
}
