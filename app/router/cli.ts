// Build input only. Never bundled into the application.
import { canonical, routes, type Dest } from './routes';
const names = Object.keys(routes) as Dest[];
console.log('const ROUTES: &str = ' + JSON.stringify(names.join(' ')) + ';');
console.log("pub(crate) fn route_name(name: &str) -> Result<&'static str> { match name {");
for (const name of names)
  console.log(JSON.stringify(name) + '=>Ok(' + JSON.stringify(canonical(name)) + '),');
console.log('_=>bail!("Unknown route {name:?}. Choose from {ROUTES}"), } }');

import { validate } from '../contracts/filters';
import { filters, keys } from '../pages/Search/components/SearchFilters';
validate(filters);
console.log('// search contracts');
console.log(
  'pub(crate) const SEARCH_RAILS:&[&str]=&' + JSON.stringify(filters.map((f) => f.rail)) + ';',
);
console.log('pub(crate) const SEARCH_FIELDS:&[(&str,&str,bool,&[&str])]=&[');
for (const row of keys) {
  const choices = Array.from(
    new Set(filters.filter((f) => f.key === row.key).flatMap((f) => f.options.map((o) => o[0]))),
  );
  console.log(
    '(' +
      JSON.stringify(row.key) +
      ',' +
      JSON.stringify(row.alias ?? row.key) +
      ',' +
      (row.wire === 'uint') +
      ',&' +
      JSON.stringify(choices) +
      '),',
  );
}
console.log('];');
import { sharedResources } from './cache';
for (const [name, items] of [
  ['TAB_RAILS', sharedResources.rails],
  ['TAB_RESOURCES', sharedResources.headers],
] as const) {
  if (
    items.length > 64 ||
    new Set(items).size !== items.length ||
    items.some((k) => !/^[a-zA-Z][a-zA-Z0-9._-]{0,63}$/.test(k))
  )
    throw new Error('Invalid tab resource keys');
  console.log('pub(crate) const ' + name + ':&[&str]=&' + JSON.stringify(items) + ';');
}

import { chrome, destinations } from '../layouts/Chrome';
if (new Set(destinations).size !== 4) throw new Error('Expected four unique dock targets');
console.log('pub(crate) const TABS:[&str;4]=' + JSON.stringify(destinations) + ';');
console.log('pub(crate) const FRAMES:&[(&str,[crate::app::layout_metrics::Frame;2])]=&[');
for (const name of names) {
  const pair = [false, true].map((room) => {
    const f = chrome(name, room);
    return (
      'crate::app::layout_metrics::Frame{bar:' +
      f.bar +
      ',inset:' +
      f.inset +
      ',mini:' +
      f.mini +
      ',resume:' +
      f.resume +
      '}'
    );
  });
  console.log('(' + JSON.stringify(name) + ',[' + pair.join(',') + ']),');
}
console.log('];');

import { sheetRoutes } from './routes';
console.log('pub(crate) const ROUTE_SHEETS: &[(&str,&str,&[&str])]=&[');
for (const rule of sheetRoutes) {
  console.log(
    '(' +
      JSON.stringify(rule.name) +
      ',' +
      JSON.stringify(rule.widget) +
      ',&' +
      JSON.stringify(rule.embeddedTabs ?? []) +
      '),',
  );
}
console.log('];');
