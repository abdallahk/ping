<?php

namespace Tests\Feature;

use App\Domains\Sales\Models\Customer;
use App\Domains\Sales\Models\Order;
use App\Domains\Sales\Models\OrderItem;
use App\Domains\Sales\Notifications\OrderShipped;
use App\Highlevel\Blocks;
use App\Models\User;
use Carbon\CarbonImmutable;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Notification;
use Illuminate\Support\Facades\Queue;
use Illuminate\Support\Str;
use Illuminate\Testing\TestResponse;
use Inertia\Inertia;
use Tests\TestCase;

/**
 * The orders page's table, as the browser asks it: searched, filtered,
 * in a view, sorted, grouped and paged on the server, and its rows acted on.
 */
class HighlevelPagesTest extends TestCase
{
    use RefreshDatabase;

    protected $connectionsToTransact = [null, 'analytics'];

    private function user(?string $role = null): User
    {
        $user = User::factory()->create();
        $user->role = $role;
        $user->save();

        return $user;
    }

    /** @var array<string, Order> */
    private array $orders = [];

    private Customer $ada;

    private Customer $alan;

    /** Five orders of two customers, made a minute apart: A-1 first. */
    private function orders(User $owner, ?User $other = null): void
    {
        $this->ada = Customer::create(['name' => 'Ada Lovelace', 'email' => 'ada@example.com']);
        $this->alan = Customer::create(['name' => 'Alan Turing', 'email' => 'alan@example.org']);
        $rows = [
            ['A-1', 'draft', 10, $this->ada, 'gift wrap', $owner],
            ['A-2', 'paid', 20, $this->ada, null, $owner],
            ['A-3', 'paid', 30, $this->alan, 'gift card', $other ?? $owner],
            ['A-4', 'shipped', 40, $this->alan, null, $other ?? $owner],
            ['A-5', 'draft', 50, $this->alan, null, $other ?? $owner],
        ];
        foreach ($rows as $i => [$number, $status, $total, $customer, $note, $by]) {
            $order = new Order;
            $order->forceFill([
                'number' => $number,
                'status' => $status,
                'total' => $total,
                'note' => $note,
                'customer_id' => $customer->id,
                'owner_id' => $by->id,
                'created_at' => now()->subMinutes(10 - $i),
            ])->save();
            $this->orders[$number] = $order;
        }
    }

    /** @param array<string, mixed> $asked */
    private function table(array $asked = []): TestResponse
    {
        $url = route('highlevel.orders.index.data', ['block' => 'records']);

        return $this->getJson($asked === [] ? $url : $url.'?'.http_build_query(['records' => $asked]));
    }

    /** @param array<string, mixed> $body */
    private function act(array $body): TestResponse
    {
        return $this->postJson(route('highlevel.orders.index.act', ['block' => 'records']), $body);
    }

    private function numbers(TestResponse $response): array
    {
        return array_column($response->json('rows'), 'number');
    }

    public function test_a_table_counts_its_views_values_and_totals(): void
    {
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);

        $all = $this->table()->assertOk()
            ->assertJsonPath('total', 5)
            ->assertJsonPath('page', 1)
            ->assertJsonPath('per_page', 25)
            ->assertJsonPath('from', 1)
            ->assertJsonPath('to', 5)
            ->assertJsonPath('sort', '-created_at')
            ->assertJsonPath('view', 'all')
            ->assertJsonPath('views', ['all' => 5, 'drafts' => 2, 'to_ship' => 2, 'shipped' => 1])
            ->assertJsonPath('facets.status', ['draft' => 2, 'paid' => 2, 'shipped' => 1])
            ->assertJsonPath('group', null);
        $this->assertSame(['A-5', 'A-4', 'A-3', 'A-2', 'A-1'], $this->numbers($all));
        $this->assertEquals(150, $all->json('summaries.total'));

        // A row carries its columns, the line under one, its page and what the user may do to it.
        $first = $all->json('rows.0');
        $this->assertSame('alan@example.org', $first['customer']['email']);
        $this->assertSame('Alan Turing', $first['customer']['name']);
        $this->assertSame(route('highlevel.orders.show', $this->orders['A-5']), $first['_url']);
        $this->assertSame(['pay' => true, 'add_item' => true, 'receipt' => true, 'delete' => true, 'update' => true], $first['_can']);
    }

    public function test_a_table_is_searched_filtered_and_narrowed_to_a_view(): void
    {
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);

        // Search reaches its own columns and the customer's name.
        $this->assertSame(['A-3', 'A-1'], $this->numbers($this->table(['search' => 'gift'])));
        $this->assertSame(['A-5', 'A-4', 'A-3'], $this->numbers($this->table(['search' => 'turing'])));
        $this->table(['search' => 'nobody'])->assertJsonPath('total', 0)->assertJsonPath('from', null);

        // Filters: values of an enum, records of a relation, a range of a number.
        $paid = $this->table(['filter' => ['status' => ['paid']]]);
        $this->assertSame(['A-3', 'A-2'], $this->numbers($paid));
        // A filter's own counts leave it out, so its other values can still be chosen.
        $paid->assertJsonPath('facets.status', ['draft' => 2, 'paid' => 2, 'shipped' => 1]);
        $this->assertSame(['A-2', 'A-1'], $this->numbers($this->table(['filter' => ['customer' => [$this->ada->id]]])));
        $over = $this->table(['filter' => ['total' => ['min' => 25, 'max' => 45]]]);
        $this->assertSame(['A-4', 'A-3'], $this->numbers($over));
        $this->assertEquals(70, $over->json('summaries.total'));
        // ...and the other filters do narrow the counts.
        $over->assertJsonPath('facets.status', ['paid' => 1, 'shipped' => 1]);

        // A view narrows the rows, not the counts of the views.
        $toShip = $this->table(['view' => 'to_ship']);
        $this->assertSame(['A-3', 'A-2'], $this->numbers($toShip));
        $toShip->assertJsonPath('view', 'to_ship')->assertJsonPath('views.all', 5)->assertJsonPath('views.drafts', 2);
        // The views count what is searched and filtered.
        $this->table(['search' => 'gift'])->assertJsonPath('views', ['all' => 2, 'drafts' => 1, 'to_ship' => 1, 'shipped' => 0]);
        // A view it does not have is all of them.
        $this->table(['view' => 'lost'])->assertJsonPath('view', 'all')->assertJsonPath('total', 5);
    }

    public function test_a_table_is_sorted_grouped_and_paged(): void
    {
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);

        $this->assertSame(['A-1', 'A-2', 'A-3', 'A-4', 'A-5'], $this->numbers($this->table(['sort' => 'total'])));
        $this->assertSame(['A-5', 'A-4', 'A-3', 'A-2', 'A-1'], $this->numbers($this->table(['sort' => '-total'])));
        // A column it does not sort by keeps its own order.
        $this->table(['sort' => 'note'])->assertJsonPath('sort', '-created_at');

        // Grouped: by the group first, and each group counted and summed over every record in it.
        $grouped = $this->table(['group' => 'status', 'sort' => 'total']);
        $this->assertSame(['A-1', 'A-5', 'A-2', 'A-3', 'A-4'], $this->numbers($grouped));
        $grouped->assertJsonPath('group', 'status');
        $this->assertSame(2, $grouped->json('groups.draft.count'));
        $this->assertEquals(60, $grouped->json('groups.draft.summaries.total'));
        $this->assertSame(1, $grouped->json('groups.shipped.count'));
        // `none` turns off a group the table starts with; one it does not have is none.
        $this->table(['group' => 'none'])->assertJsonPath('group', null)->assertJsonPath('groups', null);
        $this->table(['group' => 'note'])->assertJsonPath('group', null);

        // Pages: one of the sizes the table offers, or its own; past the end is the last page.
        $paged = $this->table(['per_page' => 10, 'page' => 1]);
        $paged->assertJsonPath('per_page', 10)->assertJsonPath('last_page', 1);
        $this->table(['per_page' => 7])->assertJsonPath('per_page', 25);
        $this->table(['page' => 9])->assertJsonPath('page', 1)->assertJsonPath('total', 5);
    }

    public function test_a_row_is_changed_in_place_as_its_policy_allows(): void
    {
        $owner = $this->user();
        $other = $this->user();
        $this->orders($owner, $other);
        $this->actingAs($owner);

        // The owner may change their own order; the other's is skipped, not refused.
        $this->act(['action' => 'set:status', 'ids' => [$this->orders['A-1']->id, $this->orders['A-5']->id], 'value' => 'shipped'])
            ->assertOk()
            ->assertJson(['done' => 1, 'skipped' => 1, 'failed' => 0]);
        $this->assertSame('shipped', $this->orders['A-1']->fresh()->status);
        $this->assertSame('draft', $this->orders['A-5']->fresh()->status);

        // Each row says what this user may do to it.
        $rows = collect($this->table()->json('rows'))->keyBy('number');
        $this->assertTrue($rows['A-2']['_can']['update']);
        $this->assertFalse($rows['A-4']['_can']['update']);
        $this->assertFalse($rows['A-2']['_can']['delete']);

        // A value the field does not take is the caller's mistake, and nothing changes.
        $this->act(['action' => 'set:status', 'ids' => [$this->orders['A-2']->id], 'value' => 'lost'])
            ->assertStatus(422)->assertJsonValidationErrors(['value']);
        // So is a field that cannot be changed in place, or an action the table does not have.
        $this->act(['action' => 'set:total', 'ids' => [$this->orders['A-2']->id], 'value' => 1])->assertNotFound();
        $this->act(['action' => 'ship_paid', 'ids' => [$this->orders['A-2']->id]])->assertNotFound();
        $this->act(['ids' => [$this->orders['A-2']->id]])->assertStatus(422)->assertJsonValidationErrors(['action']);
    }

    public function test_an_action_runs_on_each_row_and_says_what_it_could_not_do(): void
    {
        Queue::fake();
        Notification::fake();
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);
        OrderItem::create(['order_id' => $this->orders['A-1']->id, 'description' => 'Pen', 'quantity' => 1, 'unit_price' => 10]);

        // One is paid; one is not a draft; one has nothing on it. The rows run in
        // the order of their keys, and each refusal is said once.
        $this->act(['action' => 'pay', 'ids' => [$this->orders['A-5']->id, $this->orders['A-1']->id, $this->orders['A-2']->id]])
            ->assertOk()
            ->assertJson(['done' => 1, 'skipped' => 0, 'failed' => 2])
            ->assertJsonPath('reasons', ['Order A-2 is not a draft.', 'An order with nothing on it cannot be paid.']);
        $this->assertSame('paid', $this->orders['A-1']->fresh()->status);

        // An action that asks for input takes it, by its rules.
        $this->act(['action' => 'add_item', 'ids' => [$this->orders['A-5']->id], 'input' => ['description' => 'Ink']])
            ->assertStatus(422)->assertJsonValidationErrors(['input.quantity', 'input.unit_price']);
        $this->act(['action' => 'add_item', 'ids' => [$this->orders['A-5']->id], 'input' => ['description' => 'Ink', 'quantity' => 2, 'unit_price' => 3]])
            ->assertOk()->assertJson(['done' => 1]);
        $this->assertSame(1, OrderItem::where('order_id', $this->orders['A-5']->id)->count());
    }

    public function test_every_row_that_matches_is_acted_on_not_only_the_page(): void
    {
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);

        // Every draft the table's search finds: A-1 is one, A-5 is not.
        $this->act(['action' => 'delete', 'all' => true, 'query' => ['search' => 'gift', 'view' => 'drafts']])
            ->assertOk()->assertJson(['done' => 1]);
        $this->assertNull(Order::find($this->orders['A-1']->id));
        $this->assertNotNull(Order::find($this->orders['A-5']->id));

        // With a filter: every paid order.
        $this->act(['action' => 'set:status', 'all' => true, 'query' => ['filter' => ['status' => ['paid']]], 'value' => 'shipped'])
            ->assertOk()->assertJson(['done' => 2]);
        $this->assertSame(3, Order::where('status', 'shipped')->count());
    }

    public function test_what_belongs_to_a_record_is_made_and_changed_on_its_page(): void
    {
        if (! class_exists(Inertia::class)) {
            // A bare Laravel has no Inertia: the toast a page flashes is not what this test reads.
            eval('namespace Inertia; class Inertia { public static function flash(...$given): void {} public static function share(...$given): void {} }');
        }
        $owner = $this->user();
        $this->orders($owner);
        $this->actingAs($owner);
        $order = $this->orders['A-1'];
        $page = route('highlevel.orders.show', $order);
        $pen = OrderItem::create(['order_id' => $order->id, 'description' => 'Pen', 'quantity' => 1, 'unit_price' => 10]);
        OrderItem::create(['order_id' => $this->orders['A-2']->id, 'description' => 'Ink', 'quantity' => 2, 'unit_price' => 3]);

        // The page's table lists the record's own, each with where a change is sent and what it starts from.
        $rows = $this->getJson(route('highlevel.orders.show.data', ['record' => $order, 'block' => 'items']))->assertOk()->json('rows');
        $this->assertSame(['Pen'], array_column($rows, 'description'));
        $this->assertSame(route('highlevel.order_items.update', $pen), $rows[0]['_edit']);
        $this->assertSame(['description' => 'Pen', 'quantity' => 1], array_intersect_key($rows[0]['_values'], ['description' => 1, 'quantity' => 1]));
        $this->assertArrayNotHasKey('order_id', $rows[0]['_values']);

        // One made there goes back there, to the record it was made for.
        $this->from($page)
            ->post(route('highlevel.order_items.store'), ['order_id' => $order->id, 'description' => 'Ink', 'quantity' => 3, 'unit_price' => 2, '_back' => 1])
            ->assertRedirect($page);
        $this->assertSame(['Pen', 'Ink'], $order->items()->orderBy('id')->pluck('description')->all());

        // So does one changed there; what was not sent stays as it was.
        $this->from($page)->patch($rows[0]['_edit'], ['description' => 'Pencil', '_back' => 1])->assertRedirect($page);
        $this->assertSame(['Pencil', 1], [$pen->fresh()->description, $pen->fresh()->quantity]);

        // Made anywhere else, it opens on its own page.
        $made = $this->post(route('highlevel.order_items.store'), ['order_id' => $order->id, 'description' => 'Nib', 'quantity' => 1, 'unit_price' => 1]);
        $made->assertRedirect(route('highlevel.order_items.show', OrderItem::where('description', 'Nib')->sole()));
    }

    /**
     * The orders table's rows as a file, read back as a list of rows.
     *
     * @param  array<string, mixed>  $asked
     * @return list<list<string>>
     */
    private function csv(array $asked): array
    {
        $response = $this->get(route('highlevel.orders.index.export', ['block' => 'records']).'?'.http_build_query($asked + ['format' => 'csv']));
        $response->assertOk();
        $this->assertStringStartsWith('text/csv', $response->headers->get('Content-Type'));
        $this->assertStringContainsString('orders-'.now()->format('Y-m-d').'.csv', $response->headers->get('Content-Disposition'));
        $text = $response->streamedContent();
        $this->assertStringStartsWith("\u{FEFF}", $text);
        $lines = preg_split('/\r?\n/', trim(substr($text, 3)));

        return array_map(fn (string $line) => str_getcsv($line, ',', '"', ''), $lines);
    }

    public function test_a_tables_rows_are_downloaded_as_the_table_shows_them(): void
    {
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);

        // Every column, in the table's order; the rows the table is asked for, in its order.
        $paid = $this->csv(['records' => ['filter' => ['status' => ['paid']]]]);
        $this->assertSame(['Number', 'Customer email', 'Status', 'Customer', 'Total', 'Note', 'Placed'], $paid[0]);
        $this->assertCount(3, $paid);
        $this->assertSame(['A-3', 'alan@example.org', 'Paid', 'Alan Turing', '30.00', 'gift card'], array_slice($paid[1], 0, 6));
        $this->assertMatchesRegularExpression('/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}$/', $paid[1][6]);
        $this->assertSame(['A-2', '20.00', ''], [$paid[2][0], $paid[2][4], $paid[2][5]]);

        // The columns asked for, whichever order they are asked in; the search, view and sort it is given.
        $this->assertSame(
            [['Number', 'Total'], ['A-1', '10.00'], ['A-5', '50.00']],
            $this->csv(['columns' => ['total', 'number'], 'records' => ['view' => 'drafts', 'sort' => 'total']]),
        );
        $this->assertSame([['Number'], ['A-3'], ['A-1']], $this->csv(['columns' => ['number'], 'records' => ['search' => 'gift']]));

        // The rows chosen, and not the page they were on.
        $this->assertSame(
            [['Number'], ['A-5'], ['A-1']],
            $this->csv(['columns' => ['number'], 'ids' => [$this->orders['A-1']->id, $this->orders['A-5']->id], 'records' => ['page' => 3]]),
        );

        // Text a spreadsheet would run is kept as text.
        $this->orders['A-2']->forceFill(['note' => '=HYPERLINK("http://example.com")'])->save();
        $this->assertSame([['Note'], ['\'=HYPERLINK("http://example.com")']], $this->csv(['columns' => ['note'], 'ids' => [$this->orders['A-2']->id]]));

        // A format, or a column, it does not have is refused.
        $url = route('highlevel.orders.index.export', ['block' => 'records']);
        $this->getJson($url.'?format=pdf')->assertStatus(422)->assertJsonValidationErrors('format');
        $this->getJson($url.'?format=csv&columns[]=owner_id')->assertStatus(422);
        $this->getJson(route('highlevel.orders.index.export', ['block' => 'lost']).'?format=csv')->assertNotFound();
    }

    public function test_a_tables_rows_are_downloaded_as_an_excel_workbook(): void
    {
        if (! class_exists(\ZipArchive::class)) {
            $this->markTestSkipped('An Excel file needs PHP\'s zip extension.');
        }
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);

        $response = $this->get(route('highlevel.orders.index.export', ['block' => 'records']).'?'.http_build_query(['format' => 'xlsx', 'columns' => ['number', 'status', 'total', 'created_at'], 'records' => ['view' => 'drafts']]));
        $response->assertOk();
        $this->assertSame('application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', $response->headers->get('Content-Type'));
        $this->assertStringContainsString('orders-'.now()->format('Y-m-d').'.xlsx', $response->headers->get('Content-Disposition'));
        $path = tempnam(sys_get_temp_dir(), 'xlsx');
        file_put_contents($path, $response->streamedContent());

        $zip = new \ZipArchive;
        $this->assertTrue($zip->open($path));
        foreach (['[Content_Types].xml', '_rels/.rels', 'xl/workbook.xml', 'xl/_rels/workbook.xml.rels', 'xl/styles.xml', 'xl/worksheets/sheet1.xml'] as $part) {
            $xml = $zip->getFromName($part);
            $this->assertIsString($xml, "{$part} is in the workbook");
            $this->assertTrue((new \DOMDocument)->loadXML($xml), "{$part} is well formed");
        }
        $this->assertStringContainsString('<sheet name="Orders"', $zip->getFromName('xl/workbook.xml'));

        // Three rows: the column names, then the drafts, newest first; text as text, numbers and dates as numbers.
        $sheet = new \DOMDocument;
        $sheet->loadXML($zip->getFromName('xl/worksheets/sheet1.xml'));
        $zip->close();
        unlink($path);
        $rows = [];
        foreach ($sheet->getElementsByTagName('row') as $row) {
            $cells = [];
            foreach ($row->getElementsByTagName('c') as $c) {
                $cells[] = [$c->getAttribute('t') ?: 'n', $c->getAttribute('s'), $c->textContent];
            }
            $rows[] = $cells;
        }
        $this->assertCount(3, $rows);
        $this->assertSame([['inlineStr', '1', 'Number'], ['inlineStr', '1', 'Status'], ['inlineStr', '1', 'Total'], ['inlineStr', '1', 'Placed']], $rows[0]);
        $this->assertSame([['inlineStr', '', 'A-5'], ['inlineStr', '', 'Draft'], ['n', '4', '50']], array_slice($rows[1], 0, 3));
        [$kind, $style, $serial] = $rows[1][3];
        $this->assertSame(['n', '3'], [$kind, $style]);
        $this->assertEqualsWithDelta(now()->timestamp / 86400 + 25569 + now()->getOffset() / 86400, (float) $serial, 1 / 24);
        $this->assertSame('A-1', $rows[2][0][2]);
        $this->assertStringContainsString('<autoFilter ref="A1:D3"/>', $sheet->saveXML());
        $this->assertStringContainsString('state="frozen"', $sheet->saveXML());
    }

    /**
     * Orders made from a CSV file, or only checked.
     *
     * @param  array<string, int>  $columns
     */
    private function import(string $csv, array $columns, bool $check = false): TestResponse
    {
        return $this->post(route('highlevel.orders.index.import', ['block' => 'records']), [
            'file' => UploadedFile::fake()->createWithContent('orders.csv', $csv),
            'columns' => $columns,
            'check' => $check ? '1' : '0',
        ], ['Accept' => 'application/json']);
    }

    public function test_records_are_made_from_the_rows_of_a_file(): void
    {
        $admin = $this->user('admin');
        $this->orders($admin);
        $this->actingAs($admin);
        $csv = implode("\n", [
            "\u{FEFF}Number,Status,Total,Customer,Owner,Note",
            "B-1,Paid,\"$1,234.50\",Ada Lovelace,{$admin->email},\"Wrap it, please\"",
            "B-2,DRAFT,10,alan@example.org,{$admin->name},",
            ',,,,,',
            "A-1,paid,5,ada lovelace,{$admin->email},",
            "B-3,lost,5,Nobody,{$admin->email},",
        ]);
        $columns = ['number' => 0, 'status' => 1, 'total' => 2, 'customer_id' => 3, 'owner_id' => 4, 'note' => 5];

        // Checked first: nothing is made, and the rows that would not be are said.
        $checked = $this->import($csv, $columns, true)->assertOk()
            ->assertJson(['checked' => true, 'rows' => 4, 'made' => 0, 'ready' => 2, 'failed' => 2]);
        $this->assertSame([5, 6], array_column($checked->json('failures'), 'row'));
        $this->assertSame(5, Order::count());

        // Imported: each row as the form makes one; a relation by what it is called, a number as a spreadsheet writes it.
        $made = $this->import($csv, $columns)->assertOk()
            ->assertJson(['checked' => false, 'rows' => 4, 'made' => 2, 'failed' => 2])
            ->assertJsonPath('header', ['Number', 'Status', 'Total', 'Customer', 'Owner', 'Note']);
        $b1 = Order::where('number', 'B-1')->sole();
        $this->assertSame(['paid', 1234.5, $this->ada->id, $admin->id, 'Wrap it, please'], [$b1->status instanceof \BackedEnum ? $b1->status->value : $b1->status, (float) $b1->total, $b1->customer_id, $b1->owner_id, $b1->note]);
        $b2 = Order::where('number', 'B-2')->sole();
        $this->assertSame([$this->alan->id, null], [$b2->customer_id, $b2->note]);

        // A row that breaks a rule is given back with its cells and what was wrong.
        [$taken, $lost] = $made->json('failures');
        $this->assertSame(['row' => 5, 'cells' => ['A-1', 'paid', '5', 'ada lovelace', $admin->email, '']], ['row' => $taken['row'], 'cells' => $taken['cells']]);
        $this->assertSame(['The number has already been taken.'], $taken['errors']);
        $this->assertContains('No customer is called “Nobody”.', $lost['errors']);
        $this->assertContains('The selected status is invalid.', $lost['errors']);
        $this->assertSame(7, Order::count());

        // A file separated by semicolons, in Windows' encoding; a field left out takes its default.
        $windows = mb_convert_encoding("Ref;Client;By;Note\r\nC-1;Ada Lovelace;{$admin->email};Café\r\n", 'Windows-1252', 'UTF-8');
        $this->import($windows, ['number' => 0, 'customer_id' => 1, 'owner_id' => 2, 'note' => 3])->assertOk()->assertJson(['made' => 1, 'failed' => 0]);
        $c1 = Order::where('number', 'C-1')->sole();
        $this->assertSame('Café', $c1->note);
        $this->assertSame('draft', $c1->status instanceof \BackedEnum ? $c1->status->value : $c1->status);
    }

    public function test_a_file_that_cannot_be_imported_is_refused_whole(): void
    {
        $admin = $this->user('admin');
        $this->actingAs($admin);
        Customer::create(['name' => 'Ada Lovelace', 'email' => 'ada@example.com']);

        // A field every order needs, in no column.
        $this->import("Number,Customer\nB-1,Ada Lovelace\n", ['number' => 0, 'customer_id' => 1])
            ->assertStatus(422)->assertJsonValidationErrors(['columns' => 'Every row needs Owner']);
        // A field the form does not take, a column the file does not have, a file with no rows.
        $this->import("Number\nB-1\n", ['number' => 0, 'secret' => 0])->assertStatus(422)->assertJsonValidationErrors('columns');
        $this->import("Number,Customer,Owner\nB-1,Ada,me\n", ['number' => 0, 'customer_id' => 1, 'owner_id' => 7])->assertStatus(422)->assertJsonValidationErrors('columns.owner_id');
        $this->import("Number,Customer,Owner\n", ['number' => 0, 'customer_id' => 1, 'owner_id' => 2])->assertStatus(422)->assertJsonValidationErrors(['file' => 'no rows']);
        // More rows than are imported at once.
        $many = "Number,Customer,Owner\n".str_repeat("X,Ada Lovelace,{$admin->email}\n", 10001);
        $this->import($many, ['number' => 0, 'customer_id' => 1, 'owner_id' => 2])->assertStatus(422)->assertJsonValidationErrors(['file' => '10,001 rows']);
        $this->assertSame(0, Order::count());
    }

    public function test_calendar_ranges_start_at_the_top_of_the_day_month_quarter_and_year(): void
    {
        $this->travelTo(CarbonImmutable::parse('2026-03-14 09:30:00'));
        $at = fn (string $range, int $back = 0) => array_map(
            fn (CarbonImmutable $d) => $d->format('Y-m-d H:i'),
            Blocks::window($range, $back),
        );
        $this->assertSame(['2026-03-14 00:00', '2026-03-14 09:30'], $at('today'));
        // The one before is as far into the day, month, quarter or year before.
        $this->assertSame(['2026-03-13 00:00', '2026-03-13 09:30'], $at('today', 1));
        $this->assertSame(['2026-03-01 00:00', '2026-03-14 09:30'], $at('mtd'));
        $this->assertSame(['2026-02-01 00:00', '2026-02-14 09:30'], $at('mtd', 1));
        $this->assertSame(['2026-01-01 00:00', '2026-03-14 09:30'], $at('qtd'));
        $this->assertSame(['2025-10-01 00:00', '2025-12-12 09:30'], $at('qtd', 1));
        $this->assertSame(['2025-01-01 00:00', '2025-03-14 09:30'], $at('ytd', 1));

        // Today, hour by hour, up to the one it is.
        $this->orders($this->user());
        $hours = Blocks::overTime(Order::query(), 'count', 'created_at', 'today');
        $this->assertSame('hour', $hours['unit']);
        $this->assertCount(10, $hours['keys']);
        $this->assertSame('2026-03-14 09:00', $hours['keys'][9]);
        $this->assertSame(5, $hours['series'][0]['values'][9]);

        // Late in a long month, the one before ends where this one starts.
        $this->travelTo(CarbonImmutable::parse('2026-03-31 12:00:00'));
        $this->assertSame(['2026-02-01 00:00', '2026-03-01 00:00'], $at('mtd', 1));
    }

    public function test_a_block_reads_the_range_picked_from_its_own_menu(): void
    {
        $this->travelTo(CarbonImmutable::parse('2026-03-14 09:30:00'));
        foreach (['2026-03-14 08:00', '2026-03-02 12:00', '2026-02-10 12:00', '2026-01-20 12:00', '2025-12-01 12:00'] as $i => $at) {
            $customer = Customer::create(['name' => "Customer {$i}", 'email' => "c{$i}@example.com"]);
            $customer->forceFill(['created_at' => $at])->save();
        }
        $this->actingAs($this->user());
        $read = fn (array $asked = []) => $this->getJson(
            route('highlevel.pages.overview.data', ['block' => 'customers']).($asked === [] ? '' : '?'.http_build_query($asked)),
        )->assertOk();

        // It starts on this month so far, against the same days of the last.
        $read()->assertExactJson(['value' => 2, 'range' => 'mtd', 'previous' => 1]);
        $read(['customers' => ['range' => 'qtd']])->assertExactJson(['value' => 4, 'range' => 'qtd', 'previous' => 1]);
        $read(['customers' => ['range' => 'ytd']])->assertExactJson(['value' => 4, 'range' => 'ytd', 'previous' => 0]);
        // Not what its menu offers, nor the page's range: it starts where it starts.
        $read(['customers' => ['range' => '12m']])->assertJsonPath('range', 'mtd');
        $read(['range' => 'ytd'])->assertJsonPath('range', 'mtd');
    }

    public function test_the_bell_lists_what_was_kept_of_a_users_notifications(): void
    {
        $owner = $this->user();
        $other = $this->user();
        $this->orders($owner);
        $this->travelTo(now()->subMinute());
        $owner->notify(new OrderShipped($this->orders['A-1']));
        $this->travelBack();
        $owner->notify(new OrderShipped($this->orders['A-2']));
        $this->actingAs($owner);

        // Newest first, each as the entry's subject and lines say, leading to the order's page.
        $page = $this->getJson(route('highlevel.notifications.index'))->assertOk()
            ->assertJsonPath('unread', 2)
            ->assertJsonCount(2, 'items')
            ->assertJsonPath('next', null)
            ->assertJsonPath('items.0.title', 'Order A-2 has shipped')
            ->assertJsonPath('items.0.body', 'Order A-2 is on its way to Ada Lovelace.')
            ->assertJsonPath('items.0.url', route('highlevel.orders.show', $this->orders['A-2'], false))
            ->assertJsonPath('items.0.tone', 'success')
            ->assertJsonPath('items.0.read', false)
            ->assertJsonPath('items.1.title', 'Order A-1 has shipped');
        $newest = $page->json('items.0.id');

        // Read, and unread again; then everything read at once.
        $this->patchJson(route('highlevel.notifications.update', $newest), ['read' => true])->assertOk()->assertJsonPath('unread', 1);
        $this->getJson(route('highlevel.notifications.index', ['unread' => 1]))
            ->assertJsonCount(1, 'items')
            ->assertJsonPath('items.0.title', 'Order A-1 has shipped');
        $this->getJson(route('highlevel.notifications.index'))->assertJsonPath('items.0.read', true);
        $this->patchJson(route('highlevel.notifications.update', $newest), ['read' => false])->assertJsonPath('unread', 2);
        $this->patchJson(route('highlevel.notifications.update', $newest), ['read' => 'maybe'])->assertUnprocessable();
        $this->patchJson(route('highlevel.notifications.read'))->assertOk()->assertJsonPath('unread', 0);
        $this->assertSame(0, $owner->unreadNotifications()->count());

        // Someone else's are not there to be read, marked or dismissed.
        $this->actingAs($other);
        $this->getJson(route('highlevel.notifications.index'))->assertOk()->assertJsonPath('items', [])->assertJsonPath('unread', 0);
        $this->patchJson(route('highlevel.notifications.update', $newest), ['read' => true])->assertNotFound();
        $this->deleteJson(route('highlevel.notifications.destroy', $newest))->assertNotFound();

        $this->actingAs($owner);
        $this->deleteJson(route('highlevel.notifications.destroy', $newest))->assertOk()->assertJsonPath('unread', 0);
        $this->assertSame(1, $owner->notifications()->count());
    }

    public function test_the_bell_pages_and_shows_only_what_is_safe(): void
    {
        $owner = $this->user();
        $kept = fn (array $data, int $minutes) => $owner->notifications()->create([
            'id' => (string) Str::uuid(),
            'type' => 'App\\Notifications\\StockRanLow',
            'data' => $data,
            'created_at' => now()->subMinutes($minutes),
        ]);
        for ($i = 0; $i < 23; $i++) {
            $kept(['sku' => "S-{$i}"], 30 + $i);
        }
        $kept(['notice' => ['title' => 'Look here', 'url' => 'javascript:alert(1)', 'tone' => 'loud']], 1);
        $kept(['notice' => ['title' => ' ', 'url' => '/orders/1', 'tone' => 'danger']], 2);
        $this->actingAs($owner);

        $first = $this->getJson(route('highlevel.notifications.index'))->assertOk()
            ->assertJsonCount(20, 'items')
            ->assertJsonPath('unread', 25)
            // Nothing that runs, and only the tones the app has.
            ->assertJsonPath('items.0.title', 'Look here')
            ->assertJsonPath('items.0.url', null)
            ->assertJsonPath('items.0.tone', null)
            // Stored without a notice, or with an empty title: called after its class.
            ->assertJsonPath('items.1.title', 'Stock ran low')
            ->assertJsonPath('items.1.url', '/orders/1')
            ->assertJsonPath('items.1.tone', 'danger')
            ->assertJsonPath('items.2.title', 'Stock ran low')
            ->assertJsonPath('items.2.body', null);
        $next = $first->json('next');
        $this->assertNotNull($next);
        $this->getJson(route('highlevel.notifications.index', ['cursor' => $next]))->assertOk()
            ->assertJsonCount(5, 'items')
            ->assertJsonPath('next', null);
    }

    public function test_a_guest_reads_and_acts_on_nothing(): void
    {
        $admin = $this->user('admin');
        $this->orders($admin);

        $this->table()->assertUnauthorized();
        $this->act(['action' => 'delete', 'ids' => [$this->orders['A-1']->id]])->assertUnauthorized();
        $this->getJson(route('highlevel.orders.index.export', ['block' => 'records']).'?format=csv')->assertUnauthorized();
        $this->import("Number\nB-1\n", ['number' => 0])->assertUnauthorized();
        $this->getJson(route('highlevel.notifications.index'))->assertUnauthorized();
        $this->patchJson(route('highlevel.notifications.read'))->assertUnauthorized();
        $this->assertSame(5, Order::count());
    }
}
