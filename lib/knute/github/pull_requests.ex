defmodule Knute.GitHub.PullRequests do
  @moduledoc "Create PRs with correct base branch for stacking."

  def create_for_issue(issue_number) do
    repo_root = get_repo_root()

    case find_worktree(repo_root, issue_number) do
      nil ->
        {:error, :no_worktree}

      worktree ->
        create_pr(repo_root, worktree)
    end
  end

  def create_pr(repo_root, worktree) do
    issue_number = worktree[:issue_number]
    branch = worktree[:branch]
    title = worktree[:title] || "Fix ##{issue_number}"

    # Push the branch
    case System.cmd("git", ["-C", worktree[:path], "push", "-u", "origin", branch], stderr_to_stdout: true) do
      {_, 0} -> :ok
      {err, _} -> {:error, "push failed: #{String.trim(err)}"}
    end

    # Determine base branch (for stacked PRs)
    base = resolve_pr_base(repo_root, worktree)

    # Create PR
    args = [
      "pr", "create",
      "--title", title,
      "--body", pr_body(issue_number),
      "--base", base,
      "--head", branch
    ]

    case System.cmd("gh", args, stderr_to_stdout: true, cd: worktree[:path]) do
      {url, 0} -> {:ok, String.trim(url)}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def list_open do
    case System.cmd("gh", ["pr", "list", "--json", "number,title,headRefName,baseRefName,state,url"],
           stderr_to_stdout: true
         ) do
      {output, 0} -> {:ok, Jason.decode!(output, keys: :atoms)}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def list_merged(since_minutes \\ 60) do
    case System.cmd(
           "gh",
           [
             "pr", "list",
             "--state", "merged",
             "--json", "number,title,headRefName,mergedAt",
             "--limit", "20"
           ],
           stderr_to_stdout: true
         ) do
      {output, 0} ->
        prs =
          output
          |> Jason.decode!(keys: :atoms)
          |> Enum.filter(fn pr ->
            case DateTime.from_iso8601(pr[:mergedAt] || "") do
              {:ok, merged_at, _} ->
                DateTime.diff(DateTime.utc_now(), merged_at, :minute) <= since_minutes

              _ ->
                false
            end
          end)

        {:ok, prs}

      {err, _} ->
        {:error, String.trim(err)}
    end
  end

  defp resolve_pr_base(repo_root, worktree) do
    deps = worktree[:depends_on] || []

    case deps do
      [dep | _] ->
        # Find the dependency's branch
        case Knute.Worktree.list(repo_root) do
          {:ok, worktrees} ->
            case Enum.find(worktrees, fn wt -> Map.get(wt, :issue_number) == dep end) do
              nil -> default_branch(repo_root)
              dep_wt -> dep_wt[:branch] || default_branch(repo_root)
            end

          _ ->
            default_branch(repo_root)
        end

      _ ->
        default_branch(repo_root)
    end
  end

  defp default_branch(repo_root) do
    case Knute.Git.default_branch(repo_root) do
      {:ok, branch} -> branch
      _ -> "main"
    end
  end

  defp pr_body(issue_number) do
    """
    Closes ##{issue_number}

    ---
    Automated by [knute](https://github.com/akselsapp/knute)
    """
  end

  defp find_worktree(repo_root, issue_number) do
    case Knute.Worktree.list(repo_root) do
      {:ok, worktrees} ->
        Enum.find(worktrees, fn wt -> Map.get(wt, :issue_number) == issue_number end)

      _ ->
        nil
    end
  end

  defp get_repo_root do
    case Application.get_env(:knute, :repo_path) do
      nil ->
        {:ok, root} = Knute.Git.repo_root()
        root

      path ->
        path
    end
  end
end
