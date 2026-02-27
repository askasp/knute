defmodule Knute.Watcher.CommentWatcher do
  @moduledoc "Spawn fix agents for PR review comments mentioning knute."
  use GenServer

  require Logger

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: __MODULE__)
  end

  @impl true
  def init(_opts) do
    schedule_poll()
    {:ok, %{processed_comments: MapSet.new()}}
  end

  @impl true
  def handle_info(:poll, state) do
    state = poll_comments(state)
    schedule_poll()
    {:noreply, state}
  end

  defp poll_comments(state) do
    case Knute.GitHub.PullRequests.list_open() do
      {:ok, prs} ->
        Enum.reduce(prs, state, fn pr, acc ->
          check_pr_comments(pr, acc)
        end)

      _ ->
        state
    end
  end

  defp check_pr_comments(pr, state) do
    pr_number = pr[:number]

    case Knute.GitHub.Comments.unprocessed_comments(pr_number, state.processed_comments) do
      {:ok, comments} when comments != [] ->
        Enum.reduce(comments, state, fn comment, acc ->
          Logger.info("Processing knute comment on PR ##{pr_number}: #{String.slice(comment[:body], 0, 80)}")

          # Extract the issue number from the PR's branch name
          branch = pr[:headRefName] || ""

          case Regex.run(~r/issue-(\d+)/, branch) do
            [_, issue_num_str] ->
              issue_number = String.to_integer(issue_num_str)

              # Create a fix issue from the comment
              fix_issue = %{
                number: issue_number,
                title: "Fix PR comment on ##{pr_number}",
                body: comment[:body],
                labels: [],
                depends_on: []
              }

              case Knute.AgentPool.request_slot(fix_issue) do
                :granted -> Knute.Agent.start_for_issue(fix_issue)
                {:queued, _} -> Knute.AgentOutput.set_status(issue_number, :queued)
              end

            _ ->
              Logger.warning("Could not extract issue number from PR branch: #{branch}")
          end

          %{acc | processed_comments: MapSet.put(acc.processed_comments, comment[:id])}
        end)

      _ ->
        state
    end
  end

  defp schedule_poll do
    Process.send_after(self(), :poll, Knute.Config.comment_poll_interval())
  end
end
