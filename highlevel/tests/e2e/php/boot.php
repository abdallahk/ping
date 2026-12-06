<?php

// Start the Laravel app in the current folder, for a script that looks at its database.

require getcwd().'/vendor/autoload.php';

$app = require getcwd().'/bootstrap/app.php';
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();

// A script that throws has failed; Laravel's own handler would report it and exit with 0.
set_exception_handler(function (Throwable $e): void {
    fwrite(STDERR, '  FAILED  '.get_class($e).': '.$e->getMessage().' at '.$e->getFile().':'.$e->getLine()."\n");
    exit(1);
});

function check(bool $ok, string $what): void
{
    if (! $ok) {
        fwrite(STDERR, "  FAILED  {$what}\n");
        exit(1);
    }
    echo "  ok  {$what}\n";
}
