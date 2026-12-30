// Build input only. Never bundled into the application.
import { canonical, routes, type Dest } from './routes';
const names = Object.keys(routes) as Dest[];
console.log('const ROUTES: &str = ' + JSON.stringify(names.join(' ')) + ';');
console.log("pub(crate) fn route_name(name: &str) -> Result<&'static str> { match name {");
for (const name of names)
  console.log(JSON.stringify(name) + '=>Ok(' + JSON.stringify(canonical(name)) + '),');
console.log('_=>bail!("Unknown route {name:?}. Choose from {ROUTES}"), } }');
