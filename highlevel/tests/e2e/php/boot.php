<?php

// Start the Laravel app in the current folder, for a script that looks at its database.

require getcwd().'/vendor/autoload.php';

$app = require getcwd().'/bootstrap/app.php';
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();

function check(bool $ok, string $what): void
{
    if (! $ok) {
        fwrite(STDERR, "  FAILED  {$what}\n");
        exit(1);
    }
    echo "  ok  {$what}\n";
}
