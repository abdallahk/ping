// The Highlevel console: composing an entry point. One form makes a new way
// into the app together with the work behind it: an endpoint and its action, a
// schedule and its job, a record changing and the job that listens. The rest
// of its steps are then added on the workflow, where the pluses are.
'use strict';

const pascal = (name) => String(name).split(/[^A-Za-z0-9]+/).filter(Boolean).map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join('');
const snake = (name) => lower(name).replace(/ /g, '_');
const CADENCES = ['every 5 minutes', 'hourly', 'daily at 02:00', 'weekly on monday at 08:00', 'monthly on 1 at 00:00'];
const HOWS = [['endpoint', t('An endpoint of the API')], ['schedule', t('A schedule')], ['record', t('A hook: a record created, updated or deleted')]];

/// The name the work gets when none is typed: `pay` on an order is PayOrder, `ship_paid` on all of them ShipPaidOrders.
function workName(spec) {
  if (spec.named) return spec.work;
  if (spec.how !== 'endpoint' || !spec.name || !spec.model) return '';
  return pascal(spec.name) + (spec.on === 'record' ? spec.model : pascal(plural(lower(spec.model))));
}

/// The workflow that was just made, to bring it into view.
function entryMade(spec, work) {
  const items = entryGroups().flatMap((g) => g.items);
  if (spec.how === 'endpoint') {
    const route = routes().find((r) => r.model === spec.model && r.action === work);
    return route && items.find((item) => item.play && item.play.kind === 'http' && item.play.method === route.method && item.play.path === route.path);
  }
  if (spec.how === 'schedule') return items.find((item) => item.kind === 'schedule' && item.play.job === work);
  return items.find((item) => item.kind === 'event' && item.play.model === spec.model && item.title === spec.model + ' ' + spec.moment);
}

DRAWERS['new-entry'] = (d) => {
  const served = modelNames().filter((m) => controllersOf(m).length);
  if (!d.spec) {
    d.spec = { how: served.length ? 'endpoint' : 'schedule', model: served[0] || '', on: 'record', name: '', method: 'post', allow: signsIn() ? 'authenticated' : 'public',
      moment: 'created', cadence: 'daily at 02:00', work: '', named: false, run: 'async', about: '', step: draftOf({ call: 'log.info', args: [''] }) };
  }
  const spec = d.spec;
  const how = spec.how;
  if (how === 'endpoint' && !served.includes(spec.model)) spec.model = served[0] || '';
  if (how === 'record' && !modelNames().includes(spec.model)) spec.model = modelNames()[0] || '';
  const model = spec.model;
  const given = how === 'record' || (how === 'endpoint' && spec.on === 'record');
  const shape = { params: given && model ? [{ name: snake(model), type: model }] : [], steps: [] };
  const ctrl = controllersOf(model)[0];
  const owners = model ? storedFields(model).filter((f) => f.type === 'belongs_to' && f.model === 'User').map((f) => f.name) : [];
  const domain = model && named('model', model) ? named('model', model).entry.domain : '';
  const kind = how === 'endpoint' ? 'action' : 'job';
  const address = how === 'endpoint' && ctrl ? spec.method.toUpperCase() + ' /api/' + ctrl.entry.api + endpointPath(model, { on: spec.on, name: spec.name || '…' }) : '';
  const cannot = how === 'endpoint' && !served.length ? t('No model is in the API yet. Add a resource from a model’s Table frame on the storyboard.')
    : how === 'record' && !modelNames().length ? t('There is no model yet.') : '';

  const create = () => {
    // Read when it is pressed: the name may have been typed since the form was drawn.
    const work = workName(spec);
    if (how === 'endpoint' && !/^[a-z][a-z0-9_]*$/.test(spec.name)) return showError([{ text: t('Name the endpoint in lowercase, with underscores, such as pay or mark_shipped.') }]);
    if (how === 'schedule' && !spec.cadence.trim()) return showError([{ text: t('Say when it runs, such as {example}.', { example: 'daily at 02:00' }) }]);
    if (!/^[A-Z][A-Za-z0-9]*$/.test(work)) return showError([{ text: kind === 'action' ? t('Name the action with a capitalised word, such as PayOrder.') : t('Name the job with a capitalised word, such as SendReceipt.') }]);
    if (named(kind, work)) return showError([{ text: kind === 'action' ? t('There already is an action called {name}. Choose another name, or serve the one that exists from the storyboard.', { name: work }) : t('There already is a job called {name}. Choose another name, or serve the one that exists from the storyboard.', { name: work }) }]);
    if (verbOf(spec.step) === 'call' && !spec.step.call) return showError([{ text: t('Choose the function its first step calls.') }]);
    const entry = { kind, name: work };
    const filed = how === 'schedule' ? '' : domain;
    if (filed) entry.domain = filed;
    if (shape.params.length) entry.params = shape.params;
    if (kind === 'job') {
      if (spec.run === 'sync') entry.run = 'sync';
      entry.timeout = 30;
    }
    entry.steps = [tidyStep(spec.step)];
    const link = how === 'endpoint'
      ? () => tool('add_endpoint', { model, name: spec.name, action: work, api: ctrl.entry.api, allow: spec.allow, ...(spec.method !== 'post' ? { method: spec.method } : {}), ...(spec.on === 'collection' ? { collection: true } : {}) })
      : how === 'schedule' ? () => tool('add_schedule', { cadence: spec.cadence.trim(), job: work })
        : () => tool('add_hook', { model, on: spec.moment, job: work });
    const all = async () => {
      const made = await writeFiles({ [folderOf(filed) + kind + 's/' + work + '.json']: entry });
      if (!made.ok) return made;
      const linked = await link();
      if (!linked.ok) {
        // The way in was refused: the work made for it is taken back, so that nothing is half done.
        await tool('remove', { what: kind, names: [work] });
        return linked;
      }
      if (spec.about.trim()) await tool('add_term', { term: work, text: spec.about.trim() });
      return linked;
    };
    act(all(), () => {
      S.view = 'entry';
      // Ready for its next step.
      S.drawer = { type: kind, [kind]: work, path: [1], insert: true };
    }).then((done) => {
      const item = done && entryMade(spec, work);
      if (item) focusId(item.id);
    });
  };

  return {
    over: t('New'),
    title: t('Entry point'),
    body: [
      para(t('A way into the app, and the work behind it. Make it with its first step; add the rest on its workflow, then press play to try it.')),
      field(t('What starts it'), select(how, HOWS, (v) => { spec.how = v; redrawDrawer(); }, { 'data-new': 'how' })),
      cannot && para(cannot),
      !cannot && how === 'endpoint' && [
        h('div', { class: 'row2' },
          field(t('Of which model'), select(model, served, (v) => { spec.model = v; redrawDrawer(); }, { 'data-new': 'model' })),
          field(t('Acts on'), select(spec.on, [['record', t('One {model}', { model: lower(model) })], ['collection', t('All of them')]], (v) => { spec.on = v; redrawDrawer(); }, { 'data-new': 'on' }))),
        h('div', { class: 'row2' },
          field(t('Called'), input(spec.name, (v) => { spec.name = v.trim(); if (!spec.named) { const el = document.querySelector('[data-new=work]'); if (el) el.value = workName(spec); } const at = document.querySelector('.new-address'); if (at) at.textContent = spec.method.toUpperCase() + ' /api/' + ctrl.entry.api + endpointPath(model, { on: spec.on, name: spec.name || '…' }); }, { placeholder: 'pay', 'data-new': 'name', autofocus: true }), t('Lowercase, with underscores.')),
          field(t('How'), select(spec.method, [['post', t('POST: it changes something')], ['get', t('GET: it only reads')], ['put', 'PUT'], ['patch', 'PATCH'], ['delete', 'DELETE']], (v) => { spec.method = v; redrawDrawer(); }))),
        h('p', { class: 'new-address mono' }, address),
        field(t('Who may'), select(spec.allow, [...ALLOW.filter(([k]) => signsIn() || k === 'public'), ...owners.map((o) => ['owner:' + o + ',role:admin', t('Its {field}, and admins', { field: o })])], (v) => { spec.allow = v; }, { 'data-new': 'allow' })),
      ],
      !cannot && how === 'schedule' && field(t('When'), [input(spec.cadence, (v) => { spec.cadence = v; }, { placeholder: 'daily at 02:00', list: 'new-cadences', 'data-new': 'cadence' }), h('datalist', { id: 'new-cadences' }, CADENCES.map((c) => h('option', { value: c })))], t('In words: {examples}.', { examples: 'every 5 minutes, hourly, daily at 02:00, weekly on monday at 08:00' })),
      !cannot && how === 'record' && h('div', { class: 'row2' },
        field(t('Which model'), select(model, modelNames(), (v) => { spec.model = v; redrawDrawer(); }, { 'data-new': 'model' })),
        field(t('When'), select(spec.moment, ['created', 'updated', 'deleted'].map((x) => [x, moment(x, 'when')]), (v) => { spec.moment = v; }, { 'data-new': 'moment' }))),
      !cannot && sec(t('The work it does'),
        h('div', { class: 'row2' },
          field(kind === 'action' ? t('The action it runs') : t('The job it starts'), input(workName(spec), (v) => { spec.work = v.trim(); spec.named = !!spec.work; }, { placeholder: kind === 'action' ? 'PayOrder' : how === 'schedule' ? 'PruneDrafts' : 'SendReceipt', 'data-new': 'work' }), t('What it does, capitalised.')),
          kind === 'job'
            ? field(t('Runs'), select(spec.run, [['async', t('On the queue')], ['sync', t('In place')]], (v) => { spec.run = v; }))
            : field(t('It is given'), h('div', { class: 'given' }, shape.params.length ? code(shape.params[0].name + ': ' + model) : t('Nothing')))),
        kind === 'job' && shape.params.length ? para(t('It is given {param}, the record that changed.', { param: code(shape.params[0].name + ': ' + model) })) : null,
        field(t('In a sentence'), input(spec.about, (v) => { spec.about = v; }, { placeholder: t('Marks a draft order as paid and tells the customer.'), 'data-new': 'about' }), t('Optional. It becomes the comment in the code and the description in the API document.'))),
      !cannot && sec(t('Its first step'), StepForm(spec.step, shape, [0], redrawDrawer)),
    ],
    foot: !cannot && button(t('Create it'), create, 'primary'),
  };
};
