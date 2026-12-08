<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;

/*
 | A secret's hash is its SHA-384 now, 96 characters of hex where SHA-256 had
 | 64. The rows kept by the old hash stay, to be seen and revoked, but no
 | secret opens them: those tokens are made again.
 */
return new class extends Migration
{
    public function up(): void
    {
        Schema::table('mainstay_tokens', function (Blueprint $table) {
            $table->string('token', 96)->change();
        });
    }

    /* A column holding a SHA-384 stays wide: narrowing it would cost the row,
       and the shorter hash fits it as it is. */
    public function down(): void
    {
        if (DB::table('mainstay_tokens')->where('token', 'like', str_repeat('_', 65).'%')->exists()) {
            return;
        }

        /* SQL Server narrows no column an index holds. */
        Schema::table('mainstay_tokens', function (Blueprint $table) {
            $table->dropUnique(['token']);
            $table->string('token', 64)->change();
            $table->unique('token');
        });
    }
};
