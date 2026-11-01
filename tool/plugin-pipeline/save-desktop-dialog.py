"""Complete the real KDE export dialog through AT-SPI; no clipboard or synthetic keys."""
import pathlib, sys, time
import dbus

path = str(pathlib.Path(sys.argv[1]).resolve())
session = dbus.SessionBus()
address = dbus.Interface(session.get_object('org.a11y.Bus', '/org/a11y/bus'), 'org.a11y.Bus').GetAddress()
bus = dbus.bus.BusConnection(address)
root = ('org.a11y.atspi.Registry', '/org/a11y/atspi/accessible/root')

def obj(item):
    return bus.get_object(*item, introspect=False)

def name(item):
    return str(dbus.Interface(obj(item), 'org.freedesktop.DBus.Properties').Get('org.a11y.atspi.Accessible', 'Name', timeout=1))

def accessible(item):
    return dbus.Interface(obj(item), 'org.a11y.atspi.Accessible')

def descendants(item):
    pending = [item]
    seen = set()
    while pending:
        value = pending.pop()
        if value in seen:
            continue
        seen.add(value)
        yield value
        try:
            pending.extend(accessible(value).GetChildren(timeout=1))
        except dbus.DBusException:
            continue

for attempt in range(30):
    try:
        apps = accessible(root).GetChildren(timeout=1)
        portal = next((item for item in apps if name(item) == 'xdg-desktop-portal-kde'), None)
        if portal:
            dialog = next((item for item in descendants(portal) if name(item) in ['导出文件', 'Save File', 'Export File']), None)
            if dialog:
                entry = save = None
                for item in descendants(dialog):
                    api = accessible(item)
                    interfaces = api.GetInterfaces(timeout=1)
                    label = name(item)
                    if 'org.a11y.atspi.EditableText' in interfaces:
                        parent = dbus.Interface(obj(item), 'org.freedesktop.DBus.Properties').Get('org.a11y.atspi.Accessible', 'Parent', timeout=1)
                        labels = [name(target) for source in [item, parent] for kind, targets in accessible(source).GetRelationSet(timeout=1) if kind == 2 for target in targets]
                        if any(text.startswith(('名称', '文件名', 'File name', 'Name')) for text in labels):
                            entry = item
                    if label in ['保存(S)', '保存', 'Save', '&Save'] and 'org.a11y.atspi.Action' in interfaces:
                        save = item
                if entry and save:
                    editable = dbus.Interface(obj(entry), 'org.a11y.atspi.EditableText')
                    assert editable.SetTextContents(path)
                    assert str(dbus.Interface(obj(entry), 'org.a11y.atspi.Text').GetText(0, -1)) == path
                    action = dbus.Interface(obj(save), 'org.a11y.atspi.Action')
                    index = next(i for i, value in enumerate(action.GetActions()) if value[0].lower() in ['press', 'click'])
                    assert action.DoAction(index)
                    print('KDE export dialog completed')
                    break
    except dbus.DBusException:
        pass
    time.sleep(.2)
else:
    raise RuntimeError('KDE export dialog controls were not available through AT-SPI')
