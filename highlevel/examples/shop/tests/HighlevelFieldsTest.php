<?php

namespace Tests\Feature;

use App\Domains\Sales\Models\Product;
use App\Models\User;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Storage;
use Illuminate\Testing\TestResponse;
use Inertia\Inertia;
use Tests\TestCase;

/**
 * Fields that hold more than a word or a number: formatted text, tags,
 * pairs, files and images, as the pages show, filter, download and take them.
 */
class HighlevelFieldsTest extends TestCase
{
    use RefreshDatabase;

    protected $connectionsToTransact = [null, 'analytics'];

    /** @param array<string, mixed> $asked */
    private function table(array $asked = []): TestResponse
    {
        $url = route('highlevel.products.index.data', ['block' => 'records']);

        return $this->getJson($asked === [] ? $url : $url.'?'.http_build_query(['records' => $asked]));
    }

    /** @return list<Product> */
    private function products(): array
    {
        return [
            Product::factory()->create(['name' => 'Lamp', 'labels' => ['new', 'sale'], 'body' => '<h2>Bright</h2><p>A lamp &amp; a <strong>shade</strong>.</p><ul><li>Brass</li><li>Glass</li></ul>', 'specs' => ['color' => 'brass']]),
            Product::factory()->create(['name' => 'Chair', 'labels' => ['sale'], 'body' => null, 'specs' => []]),
            Product::factory()->create(['name' => 'Desk', 'labels' => ['gift'], 'body' => '<p>Oak</p>']),
        ];
    }

    public function test_a_table_filters_by_tag_and_counts_each(): void
    {
        $this->actingAs(User::factory()->create());
        $this->products();

        $all = $this->table();
        $all->assertJsonPath('total', 3)->assertJsonPath('facets.labels', ['new' => 1, 'sale' => 2, 'gift' => 1]);
        $sale = $this->table(['filter' => ['labels' => ['sale']]]);
        $this->assertEqualsCanonicalizing(['Lamp', 'Chair'], array_column($sale->json('rows'), 'name'));
        // Any of the tags chosen.
        $this->assertCount(2, $this->table(['filter' => ['labels' => ['new', 'gift']]])->json('rows'));
        // A search reads formatted text too.
        $this->assertSame(['Desk'], array_column($this->table(['search' => 'oak'])->json('rows'), 'name'));
    }

    public function test_rows_show_files_tags_and_formatted_text(): void
    {
        $this->actingAs(User::factory()->create());
        Storage::fake();
        [$lamp] = $this->products();
        $lamp->update(['photo' => UploadedFile::fake()->image('lamp.png'), 'manual' => UploadedFile::fake()->create('Lamp Manual.pdf', 3)]);

        $row = collect($this->table()->json('rows'))->firstWhere('name', 'Lamp');
        $this->assertSame(['new', 'sale'], $row['labels']);
        $this->assertSame('lamp.png', $row['photo']['name']);
        $this->assertSame('lamp-manual.pdf', $row['manual']['name']);
        $this->get($row['photo']['url'])->assertOk()->assertHeader('Content-Disposition', 'inline; filename=lamp.png');
        $this->get($row['manual']['url'])->assertOk();
        $this->assertStringContainsString('<strong>shade</strong>', $row['body']);
    }

    public function test_a_download_has_their_plain_text(): void
    {
        $this->actingAs(User::factory()->create());
        Storage::fake();
        [$lamp] = $this->products();
        $lamp->update(['manual' => UploadedFile::fake()->create('guide.pdf', 3)]);

        $response = $this->get(route('highlevel.products.index.export', ['block' => 'records']).'?'.http_build_query([
            'format' => 'csv', 'columns' => ['name', 'labels', 'manual', 'body'], 'ids' => [$lamp->id],
        ]));
        $lines = preg_split('/\r?\n/', trim(substr($response->streamedContent(), 3)));
        $this->assertSame(['Lamp', 'new, sale', 'guide.pdf', 'Bright A lamp & a shade. Brass Glass'], str_getcsv($lines[1], ',', '"', ''));
    }

    public function test_a_form_sends_files_and_takes_them_away(): void
    {
        if (! class_exists(Inertia::class)) {
            // A bare Laravel has no Inertia: the toast a page flashes is not what this test reads.
            eval('namespace Inertia; class Inertia { public static function flash(...$given): void {} public static function share(...$given): void {} }');
        }
        $this->actingAs(User::factory()->create());
        Storage::fake();

        $this->post(route('highlevel.products.store'), [
            'name' => 'Rug',
            'labels' => ['new'],
            'specs' => ['size' => 'Large'],
            'body' => '<p>Wool<script>steal()</script></p>',
            'photo' => UploadedFile::fake()->image('rug.jpg'),
        ])->assertRedirect()->assertSessionHasNoErrors();
        $rug = Product::query()->sole();
        $this->assertSame('<p>Wool</p>', $rug->body);
        $this->assertSame(['size' => 'Large'], $rug->specs);
        Storage::assertExists($rug->photo);

        // A form that changes a file posts, and says it patches.
        $photo = $rug->photo;
        $this->post(route('highlevel.products.update', $rug), ['_method' => 'patch', 'photo' => UploadedFile::fake()->image('rug-2.webp')])->assertRedirect();
        Storage::assertMissing($photo);
        $this->assertStringEndsWith('/rug-2.webp', $rug->refresh()->photo);

        // An empty value takes the file away, and empty tags and pairs are none.
        $this->post(route('highlevel.products.update', $rug), ['_method' => 'patch', 'photo' => '', 'specs' => ''])->assertRedirect()->assertSessionHasNoErrors();
        $this->assertNull($rug->refresh()->photo);
        $this->assertNull($rug->specs);
        $this->post(route('highlevel.products.update', $rug), ['_method' => 'patch', 'labels' => ''])->assertSessionHasErrors(['labels' => 'The labels field is required.']);

        // What a file is not, or a tag it does not have, is refused.
        $this->post(route('highlevel.products.update', $rug), ['_method' => 'patch', 'manual' => UploadedFile::fake()->create('notes.html', 1), 'labels' => ['old']])
            ->assertSessionHasErrors(['manual', 'labels.0']);
    }
}
