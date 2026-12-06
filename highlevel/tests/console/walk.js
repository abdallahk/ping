// Drives the console in a real browser: the wizard from an empty folder, then
// the storyboards of the example app. Needs Node with Playwright and Chromium.
//
//   node tests/console/walk.js            (the binary is target/debug/highlevel)
//   SHOTS=/some/folder node tests/console/walk.js    also saves screenshots
'use strict';

const { chromium } = require('playwright');
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const repo = path.resolve(__dirname, '..', '..');
const bin = process.env.HIGHLEVEL || path.join(repo, 'target', 'debug', 'highlevel');
const shots = process.env.SHOTS;
const started = [];

function check(what, ok) {
  if (!ok) throw new Error('not so: ' + what);
  console.log('  ok  ' + what);
}

/// Start `highlevel console` in a folder and give back its address.
function consoleIn(dir, env) {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, ['console', '--port', '0'], { cwd: dir, env: { ...process.env, ...(env || {}) } });
    started.push(child);
    let said = '';
    child.stdout.on('data', (data) => {
      said += data;
      const found = said.match(/http:\/\/\S+/);
      if (found) resolve(found[0]);
    });
    child.on('exit', () => reject(new Error('the console stopped: ' + said)));
  });
}

const entry = (dir, file) => JSON.parse(fs.readFileSync(path.join(dir, 'highlevel', file), 'utf8'));
const has = (dir, file) => fs.existsSync(path.join(dir, 'highlevel', file));

async function main() {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'highlevel-console-'));
  const empty = path.join(work, 'bookshop');
  const shop = path.join(work, 'shop');
  fs.mkdirSync(empty);
  fs.cpSync(path.join(repo, 'examples', 'shop'), shop, { recursive: true });

  // A stand-in for Claude Code: signed in, and it answers one request by
  // calling Highlevel's tools over MCP, as the real one does.
  const fake = path.join(work, 'claude');
  fs.writeFileSync(fake, fs.readFileSync(path.join(__dirname, 'fake-claude.js'), 'utf8'), { mode: 0o755 });

  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: shots ? 2 : 1 });
  global.failedPage = page;
  page.setDefaultTimeout(8000);
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('dialog', (d) => d.accept());
  const shot = async (name) => { if (shots) await page.screenshot({ path: path.join(shots, name + '.png') }); };
  const press = (label) => page.click('button:has-text("' + label + '")');
  const labelled = (label) => '.drawer .field:has(.field-label:text-is("' + label + '"))';
  const settled = () => page.waitForFunction(() => !document.body.classList.contains('busy'));

  console.log('The wizard, from an empty folder');
  await page.goto(await consoleIn(empty));
  await page.waitForSelector('.wizard');
  await shot('wizard-1-app');
  await page.fill('.wizard-card input', 'Book Shop');
  await press('Continue');
  check('a name that is not lowercase is refused', await page.isVisible('.refused'));
  await page.fill('.wizard-card input', 'bookshop');
  await press('Continue');
  await page.selectOption('.prim:has-text("Mail") select', 'log');
  await shot('wizard-2-runs-on');
  await press('Continue');
  await page.check('text=Anyone may create an account');
  await shot('wizard-3-api');
  await press('Continue');
  await page.click('.templates >> text=Shop');
  await shot('wizard-4-entities');
  await press('Continue');
  await page.selectOption('.access-row:has-text("Customer") select', 'admins');
  await shot('wizard-5-access');
  await press('Continue');
  await press('Create the app');
  await page.waitForSelector('button:has-text("Open the storyboard")');
  await shot('wizard-6-create');
  const app = entry(empty, 'app.json');
  check('the app entry has the name, the mail service and the API', app.name === 'bookshop' && app.primitives.mail === 'log' && app.apis[0].register === true);
  check('the entities are written', entry(empty, 'models/Order.json').fields.length === 5 && has(empty, 'models/Customer.json'));
  check('the access chosen is in the policy', entry(empty, 'policies/CustomerPolicy.json').rules.delete[0] === 'role:admin');
  check('each entity is in the API', has(empty, 'controllers/v1/OrderController.json') && has(empty, 'requests/v1/StoreOrderRequest.json'));
  await press('Open the storyboard');
  await page.waitForSelector('#lane-Order');
  check('the storyboard shows a lane for each entity', (await page.locator('.lane').count()) === 2);
  await shot('wizard-7-storyboard');

  console.log('The storyboards of the example app');
  await page.goto(await consoleIn(shop, { HIGHLEVEL_CLAUDE: fake }));
  await page.waitForSelector('#lane-Order');
  check('four entities and two flows are drawn', (await page.locator('.lane:not(.flow)').count()) === 4 && (await page.locator('.lane.job-lane').count()) === 2);
  check('the actions and the notifications have lanes of their own', (await page.locator('.lane.action-lane').count()) === 4 && (await page.locator('.lane.note-lane').count()) === 2);
  check('the table is drawn from the resource', (await page.locator('#lane-Order .rows th').allInnerTexts()).join(' ').toUpperCase().includes('NUMBER'));
  await shot('board');

  // Entity: add a field, which also joins the table and the forms.
  await page.click('#lane-Order .frame >> nth=0');
  await press('+ Field');
  await page.fill('.field-form input >> nth=0', 'gift_note');
  await page.selectOption('.field-form select >> nth=0', 'longtext');
  await page.check('.field-form >> text=May be empty');
  await shot('entity-add-field');
  await press('Add field');
  await settled();
  const order = () => entry(shop, 'domains/sales/models/Order.json');
  check('the field is in the entity', order().fields.some((f) => f.name === 'gift_note' && f.type === 'longtext' && f.optional));
  check('and in the table and both forms', entry(shop, 'domains/sales/resources/v1/OrderResource.json').fields.includes('gift_note')
    && entry(shop, 'domains/sales/requests/v1/StoreOrderRequest.json').fields.includes('gift_note')
    && entry(shop, 'domains/sales/requests/v1/UpdateOrderRequest.json').fields.includes('gift_note'));

  // A change the app would not be valid with is refused, and says why.
  await page.click('.pick-row:has-text("gift_note")');
  await page.selectOption('.field-form select >> nth=0', 'belongs_to');
  await press('Save field');
  await page.waitForSelector('.refused');
  check('a relation to nothing is refused and nothing is written', order().fields.find((f) => f.name === 'gift_note').type === 'longtext');
  await shot('entity-refused');
  await press('Cancel');

  // Rename through the same form: the operation that renames it everywhere.
  await page.click('.pick-row:has-text("gift_note")');
  await page.fill('.field-form input >> nth=0', 'gift_message');
  await press('Save field');
  await settled();
  check('a renamed field is renamed in the forms too', order().fields.some((f) => f.name === 'gift_message')
    && entry(shop, 'domains/sales/requests/v1/StoreOrderRequest.json').fields.includes('gift_message'));

  // Table: a filter and the order of columns.
  await page.click('#lane-Order .frame >> nth=1');
  await page.check('.sec:has-text("Filters") >> text=number');
  await settled();
  check('a filter ticked is in the controller', entry(shop, 'domains/sales/controllers/v1/OrderController.json').filters.includes('number'));
  await page.click('.ordered li:has-text("gift_message") button[title="Remove"]');
  await settled();
  check('a column removed leaves the resource', !entry(shop, 'domains/sales/resources/v1/OrderResource.json').fields.includes('gift_message'));
  await shot('table');

  // Forms.
  await page.click('#lane-Order .frame >> nth=2');
  await page.click('.ordered li:has-text("owner") button[title="Remove"]');
  await settled();
  check('an input removed leaves the request', !entry(shop, 'domains/sales/requests/v1/StoreOrderRequest.json').fields.includes('owner'));
  await shot('form');

  // Access.
  await page.click('#lane-Order .frame >> nth=4');
  await page.selectOption('.access-edit tr:has-text("delete") select', 'role');
  await page.fill('.access-edit tr:has-text("delete") input', 'manager');
  await page.click('.access-edit tr:has-text("delete") button:has-text("Add")');
  await settled();
  check('a role added is in the policy', entry(shop, 'domains/sales/policies/OrderPolicy.json').rules.delete.includes('role:manager'));
  await shot('access');

  // Triggers.
  await page.click('#lane-Order .frame >> nth=5');
  await page.selectOption('.drawer .inline select >> nth=0', 'updated');
  await page.click('.drawer .inline button:has-text("Add")');
  await settled();
  check('a trigger added becomes an event and a listener', has(shop, 'domains/sales/events/OrderUpdated.json') && has(shop, 'domains/sales/listeners/SendReceiptOnOrderUpdated.json'));
  await shot('triggers');

  // A flow: add a step that uses an earlier result, and a schedule.
  await page.click('#flow-PruneDrafts .frame >> nth=0');
  await press('+ Step');
  await page.selectOption('.step-form select.fn', 'log.warning');
  await page.fill('.step-form input >> nth=0', '$message');
  await page.fill('.step-form input >> nth=-1', '$any_removed');
  await shot('job-add-step');
  await press('Add step');
  await settled();
  const prune = () => entry(shop, 'domains/sales/jobs/PruneDrafts.json');
  check('the step is written as a call', JSON.stringify(prune().steps[4]) === JSON.stringify({ call: 'log.warning', args: ['$message'], when: '$any_removed' }));
  await page.fill('.drawer input[list="cadences"]', 'every 5 minutes');
  await press('Schedule');
  await settled();
  check('the schedule is added', JSON.stringify(entry(shop, 'schedules.json')).includes('every 5 minutes'));
  check('the flow is drawn with its steps', (await page.locator('#flow-PruneDrafts .frame').count()) === 7);
  await shot('job');

  // Actions: steps of every kind, blocks inside blocks, and the endpoints that run them.
  await page.keyboard.press('Escape');
  await page.locator('#action-ShipPaidOrders').scrollIntoViewIfNeeded();
  check('an action is drawn with what calls it and its steps', (await page.locator('#action-PayOrder .frame').count()) === 9);
  await shot('action-lanes');
  await page.click('#action-ShipPaidOrders .frame >> nth=0');
  await shot('action');
  await page.click('.drawer .block button:has-text("+ Step")');
  await page.selectOption('.step-form select.kind', 'dispatch');
  await page.selectOption(labelled('Job') + ' select', 'SendReceipt');
  await page.fill(labelled('Order (Order)') + ' input', '$order');
  await page.fill('.step-form .cond input >> nth=0', '$order.total');
  await page.selectOption('.step-form .cond select', 'is.at_least');
  await page.fill('.step-form .cond input >> nth=1', '100');
  await shot('action-add-step');
  await press('Add step');
  await settled();
  const ship = () => entry(shop, 'domains/sales/actions/ShipPaidOrders.json');
  check('a step is added inside the loop, with its condition', JSON.stringify(ship().steps[1].do[2]) === JSON.stringify({ dispatch: 'SendReceipt', args: ['$order'], when: { call: 'is.at_least', args: ['$order.total', 100] } }));
  await page.click('.drawer .pick-row:has(.step-line) >> nth=0');
  await page.fill(labelled('At most') + ' input', '50');
  await shot('action-edit-query');
  await press('Save step');
  await settled();
  check('a query is changed in its form and keeps the rest', ship().steps[0].limit === 50 && ship().steps[0].where.status === 'paid' && ship().steps[0].sort === 'created_at');

  await page.click('#lane-Order .frame >> nth=6');
  await page.fill(labelled('Called') + ' input', 'settle');
  await page.selectOption(labelled('Runs') + ' select', 'PayOrder');
  await page.selectOption(labelled('Who may') + ' select', 'role:admin');
  await shot('endpoints');
  await page.click('.drawer .actions button:text-is("Add")');
  await settled();
  check('an endpoint is added with who may call it', entry(shop, 'domains/sales/controllers/v1/OrderController.json').endpoints.some((e) => e.name === 'settle' && e.action === 'PayOrder')
    && JSON.stringify(entry(shop, 'domains/sales/policies/OrderPolicy.json').rules.settle) === '["role:admin"]');
  check('and is drawn on the entity', (await page.locator('#lane-Order .endpoints li').count()) === 5);

  await page.click('.rail-head:has-text("Actions") .add');
  await page.fill('.drawer input >> nth=0', 'ReopenOrder');
  await page.selectOption(labelled('Is given') + ' select', 'Order');
  await page.selectOption('.step-form select.kind', 'update');
  await page.fill(labelled('The record') + ' input', '$order');
  await press('+ Field');
  await page.selectOption('.step-form .field-row select', 'status');
  await page.fill('.step-form .field-row input', 'draft');
  await shot('new-action');
  await press('Create action');
  await settled();
  check('an action is created in its domain, changing the record it is given', JSON.stringify(entry(shop, 'domains/sales/actions/ReopenOrder.json').steps[0]) === JSON.stringify({ update: '$order', set: { status: 'draft' } }));

  await page.click('#note-OrderPaid .frame >> nth=0');
  await page.fill(labelled('Subject') + ' input', 'Thank you for order {order.number}');
  await page.check('.drawer >> text=kept in the app');
  await page.click('.drawer .actions button:text-is("Save")');
  await settled();
  check('a notification kept in the app with nothing to keep is refused', await page.isVisible('.refused'));
  await press('+ Value');
  const keptRow = '.drawer .field-row:has(input[placeholder="a value, or $name"]) input';
  await page.fill(keptRow + ' >> nth=0', 'order_id');
  await page.fill(keptRow + ' >> nth=1', '$order.id');
  await shot('notification');
  await page.click('.drawer .actions button:text-is("Save")');
  await settled();
  const paid = entry(shop, 'domains/sales/notifications/OrderPaid.json');
  check('a notification is changed: what it says and how it goes out', paid.subject === 'Thank you for order {order.number}' && paid.via.includes('database') && paid.via.includes('mail') && paid.data.order_id === '$order.id');
  await page.locator('#note-OrderPaid').scrollIntoViewIfNeeded();
  await shot('notification-lane');

  // A new job and a new entity.
  await page.click('.rail-head:has-text("Flows") .add');
  await page.fill('.drawer input >> nth=0', 'Welcome');
  await page.selectOption('.drawer .field:has-text("Is given") select', 'Customer');
  await page.fill('.step-form input >> nth=0', '$customer.name');
  await press('Create job');
  await settled();
  check('a job is created with its parameter', entry(shop, 'jobs/Welcome.json').params[0].type === 'Customer');
  await page.click('.rail-head:has-text("Entities") .add');
  await page.fill('.drawer input >> nth=0', 'Coupon');
  await page.fill('.drawer .field-row input >> nth=0', 'code');
  await press('Create entity');
  await settled();
  check('an entity is created with its policy and its place in the API', has(shop, 'models/Coupon.json') && has(shop, 'policies/CouponPolicy.json') && has(shop, 'controllers/v1/CouponController.json'));

  // The art board: zoomed with its tools and keys, panned by dragging, with a map of the whole.
  console.log('The art board and the entry points');
  await page.click('.drawer .close').catch(() => {});
  const zoom = () => page.evaluate(() => Number(document.querySelector('.canvas').style.zoom || 1));
  const at = () => page.evaluate(() => { const b = document.querySelector('.board'); return [b.scrollLeft, b.scrollTop]; });
  await page.keyboard.press('0');
  check('the board is at its actual size', (await zoom()) === 1 && (await page.innerText('.stage-tools .pct')) === '100%');
  await page.click('.stage-tools button >> nth=0');
  check('the tools zoom out', (await zoom()) === 0.8 && (await page.innerText('.stage-tools .pct')) === '80%');
  await page.keyboard.press('f');
  const fitted = await page.evaluate(() => { const b = document.querySelector('.board'); return [b.scrollWidth - b.clientWidth, Number(document.querySelector('.canvas').style.zoom)]; });
  check('fit brings the whole width into view', fitted[0] <= 4 && fitted[1] < 0.8);
  await page.keyboard.press('0');
  check('the map shows every lane', !(await page.isHidden('.minimap')) && (await page.locator('.minimap .mm').count()) === (await page.locator('.lane[data-map]').count()));
  await page.click('.rail a:has-text("PayOrder")');
  await page.waitForFunction(() => document.querySelector('.board').scrollTop > 400);
  const still = async () => { let was; do { was = await at(); await page.waitForTimeout(120); } while (String(was) !== String(await at())); };
  await still();
  const before = await at();
  const box = await page.locator('.board').boundingBox();
  await page.mouse.move(box.x + 700, box.y + 500);
  await page.mouse.down();
  await page.mouse.move(box.x + 540, box.y + 380, { steps: 6 });
  await page.mouse.up();
  const after = await at();
  check('dragging pans the board', after[0] - before[0] === 160 && after[1] - before[1] === 120);
  check('and a drag is not a click', !(await page.isVisible('.drawer')));
  await page.mouse.click(box.x + box.width - 60, box.y + box.height - 120);
  check('the map moves the view', (await at())[0] !== after[0] || (await at())[1] !== after[1]);
  await shot('artboard');

  // Entry points: every way in, and what happens then.
  await page.click('.seg button:has-text("Entry points")');
  await page.waitForSelector('.wf');
  const ways = await page.locator('.wf').count();
  check('every entry point is listed and drawn', ways > 30 && ways === (await page.locator('.ep-link').count()) && String(ways) === (await page.innerText('.seg .n')).trim());
  const kinds = await page.evaluate(() => ['http', 'schedule', 'command', 'event'].map((k) => document.querySelectorAll('.wf-' + k).length));
  check('by what lets them in: the API, the clock, the terminal, a record', String(kinds) === '31,3,1,2' && ways === 37);
  const pay = '#ep-post-api-v1-orders-id-pay';
  await page.click('.ep-link:has-text("/orders/{id}/pay")');
  await page.waitForFunction((id) => { const r = document.querySelector(id).getBoundingClientRect(); return r.left > 200 && r.left < 400; }, pay);
  check('an endpoint is drawn from who gets in to what comes back',
    (await page.locator(pay + ' .node-gate .exit').allInnerTexts()).join(' ') === '401 404 403'
    && (await page.innerText(pay + ' .region-action > .region-head')).includes('PayOrder')
    && (await page.innerText(pay + ' .node-answer >> nth=-1')).startsWith('200'));
  check('with what its steps refuse', (await page.locator(pay + ' .node-fail .exit').allInnerTexts()).join(' ') === '409 422');
  check('and what it sets off: a notification and a job, drawn beside it',
    (await page.locator(pay + ' .wf-spawns .node-note').count()) === 1 && (await page.innerText(pay + ' .wf-spawns .region-job > .region-head')).includes('SendReceipt'));
  await shot('entry-pay');
  await page.click(pay + ' .node-write');
  await page.waitForSelector('.drawer .step-form');
  check('a step opens in its action', (await page.innerText('.drawer-head')).includes('PayOrder') && (await page.locator(pay + ' .node-write.on').count()) === 1);
  await page.click(pay + ' .node-gate:has-text("Allowed")');
  await page.waitForSelector('.drawer h3:has-text("Order")').catch(() => {});
  check('and a check opens where it is decided', (await page.innerText('.drawer-head')).toLowerCase().includes('access'));
  await page.click('.drawer .close');
  check('a schedule runs its job', (await page.innerText('.wf-schedule >> nth=0')).includes('PruneDrafts') && (await page.locator('.wf-schedule >> nth=0').locator('.node-step').count()) >= 4);
  check('a record changing starts what listens', (await page.innerText('.wf-event >> nth=0')).includes('SendReceipt'));
  await page.fill('.rail-filter', 'settle');
  check('the list is narrowed by what is typed', (await page.locator('.ep-link:visible').count()) === 1 && (await page.locator('.wf:visible').count()) === 1);
  await page.fill('.rail-filter', '');
  check('and comes back', (await page.locator('.wf:visible').count()) === ways);
  await page.fill('.rail-filter', 'no such thing');
  check('or says that nothing matches', await page.isVisible('.ep-none'));
  await page.fill('.rail-filter', '');
  await page.keyboard.press('Escape');
  await shot('entry');
  await page.click('.seg button:has-text("Storyboard")');
  await page.waitForSelector('#lane-Order');
  check('the storyboard is where it was left', (await at())[1] > 400);

  // Functions, settings, the raw entry.
  await page.click('.rail-foot >> text=Functions');
  check('the native functions are listed as written', (await page.locator('.drawer .tag.ok').count()) === 2);
  await shot('functions');
  await page.click('.rail-foot >> text=App settings');
  await page.fill('.drawer input >> nth=1', 'Europe/London');
  await press('Save settings');
  await settled();
  check('the settings are saved', entry(shop, 'app.json').timezone === 'Europe/London');
  await press('Edit as JSON');
  await page.fill('.json', '{ "kind": "app" }');
  await press('Save');
  await page.waitForSelector('.refused');
  check('a raw entry the app is not valid with is refused', entry(shop, 'app.json').name === 'shop');

  // Review and apply.
  await page.click('.top-end .btn >> nth=0');
  await page.waitForSelector('.drawer-review');
  await shot('review');
  await page.click('.drawer-foot button');
  await settled();
  check('apply generates the code', fs.existsSync(path.join(shop, 'app', 'Models', 'Coupon.php')));
  check('and nothing is left pending', (await page.innerText('.top-end .btn >> nth=0')).trim() === 'Applied');

  // The agent: Claude Code, with Highlevel's operations as its tools.
  await page.click('.agent-btn');
  await page.waitForSelector('.agent-input');
  await shot('agent-connected');
  await page.fill('.agent-input', 'Add an optional phone number to Customer');
  await press('Send');
  await page.waitForSelector('.msg.note:has-text("Done")', { timeout: 30000 });
  check('the agent changed the app through the operations', entry(shop, 'domains/sales/models/Customer.json').fields.some((f) => f.name === 'phone' && f.optional));
  check('its tool call is shown', (await page.locator('.toolcall.ok').count()) >= 1);
  await page.waitForSelector('#lane-Customer .fields:has-text("phone")');
  check('and the storyboard follows', true);
  await shot('agent');

  check('the page logged no errors: ' + errors.join(' | '), errors.length === 0);
  await browser.close();
  fs.rmSync(work, { recursive: true, force: true });
}

main()
  .then(() => { console.log('The console works.'); })
  .catch(async (e) => {
    console.error(e.message);
    process.exitCode = 1;
    if (shots && global.failedPage) await global.failedPage.screenshot({ path: path.join(shots, 'failed.png') }).catch(() => {});
  })
  .finally(() => { started.forEach((c) => c.kill()); setTimeout(() => process.exit(), 200); });
