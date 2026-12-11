<?php

namespace Mainstay\Chat;

use Closure;
use Laravel\Ai\Contracts\Tool;
use Laravel\Ai\Gateway\StepResponse;
use Laravel\Ai\Gateway\StepResult;
use Laravel\Ai\PendingStep;
use Laravel\Ai\Responses\Data\ToolCall;
use Laravel\Ai\Streaming\Events\ToolCall as ToolCallEvent;

/*
 | laravel/ai keeps a turn, streams it and sends it back to the provider with
 | json_encode, which gives up past 512 levels: a deeper call left the
 | conversation unreadable and its approval stuck. Such a call loses its
 | arguments here, before any of that sees them, and StorableTool refuses it.
 */
class StorableCallsMiddleware
{
    public function handle(PendingStep $step, Closure $next): StepResult
    {
        $tools = array_map(fn ($tool) => $tool instanceof Tool ? new StorableTool($tool) : $tool, $step->tools);
        $result = $next($step->withTools($tools));

        return new StepResult((function () use ($result) {
            foreach ($result as $event) {
                if ($event instanceof ToolCallEvent) {
                    $this->strip($event->toolCall);
                }

                yield $event;
            }

            $response = $result->response();

            if ($response !== null) {
                $this->stripResponse($response);
            }

            return $response;
        })());
    }

    private function stripResponse(StepResponse $response): void
    {
        $stripped = [];

        foreach ($response->toolCalls as $call) {
            if ($this->strip($call)) {
                $stripped[] = $call->id;
            }
        }

        // The provider's own blocks repeat the arguments, and are stored while a turn is paused.
        $response->replayBlocks = array_map(
            fn (array $block) => in_array($block['id'] ?? null, $stripped, true) ? [...$block, 'input' => StorableTool::TOO_DEEP] : $block,
            $response->replayBlocks,
        );

        if (! StorableTool::canStore($response->replayBlocks)) {
            $response->replayBlocks = [];
        }
    }

    private function strip(ToolCall $call): bool
    {
        if (StorableTool::canStore($call->arguments)) {
            return false;
        }

        $call->arguments = StorableTool::TOO_DEEP;

        return true;
    }
}
