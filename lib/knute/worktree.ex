defmodule Knute.Worktree do
  @moduledoc "Worktree lifecycle management."

  @worktree_dir ".worktrees"

  def create(repo_root, issue_number, title, base_branch \\ nil) do
    slug = slugify(title)
    branch_name = "issue-#{issue_number}-#{slug}"
    worktree_path = Path.join([repo_root, @worktree_dir, branch_name])
    base = base_branch || "HEAD"

    File.mkdir_p!(Path.dirname(worktree_path))

    case System.cmd(
           "git",
           ["-C", repo_root, "worktree", "add", "-b", branch_name, worktree_path, base],
           stderr_to_stdout: true
         ) do
      {_, 0} ->
        write_metadata(worktree_path, %{
          issue_number: issue_number,
          title: title,
          branch: branch_name,
          created_at: DateTime.utc_now() |> DateTime.to_iso8601()
        })

        {:ok,
         %{
           path: worktree_path,
           branch: branch_name,
           issue_number: issue_number,
           slug: slug
         }}

      {err, _} ->
        {:error, String.trim(err)}
    end
  end

  def remove(repo_root, worktree_path) do
    with {_, 0} <- System.cmd("git", ["-C", repo_root, "worktree", "remove", "--force", worktree_path],
                    stderr_to_stdout: true) do
      # Also delete the branch
      branch = Path.basename(worktree_path)
      System.cmd("git", ["-C", repo_root, "branch", "-D", branch], stderr_to_stdout: true)
      :ok
    else
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def list(repo_root) do
    case Knute.Git.worktree_list(repo_root) do
      {:ok, worktrees} ->
        sessions =
          worktrees
          |> Enum.filter(fn wt -> String.contains?(Map.get(wt, :path, ""), @worktree_dir) end)
          |> Enum.map(fn wt ->
            metadata = read_metadata(wt.path)
            Map.merge(wt, metadata)
          end)

        {:ok, sessions}

      error ->
        error
    end
  end

  defp write_metadata(worktree_path, data) do
    meta_path = Path.join(worktree_path, ".knute.json")
    File.write!(meta_path, Jason.encode!(data, pretty: true))
  end

  def read_metadata(worktree_path) do
    meta_path = Path.join(worktree_path, ".knute.json")

    case File.read(meta_path) do
      {:ok, content} -> Jason.decode!(content, keys: :atoms)
      _ -> %{}
    end
  end

  defp slugify(title) do
    title
    |> String.downcase()
    |> String.replace(~r/[^a-z0-9]+/, "-")
    |> String.trim("-")
    |> String.slice(0, 40)
  end
end
