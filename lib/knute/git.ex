defmodule Knute.Git do
  @moduledoc "Git CLI wrapper."

  def repo_root(path \\ ".") do
    case System.cmd("git", ["-C", path, "rev-parse", "--show-toplevel"], stderr_to_stdout: true) do
      {root, 0} -> {:ok, String.trim(root)}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def remote_url(repo_root \\ ".") do
    case System.cmd("git", ["-C", repo_root, "remote", "get-url", "origin"], stderr_to_stdout: true) do
      {url, 0} -> {:ok, String.trim(url)}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def repo_name(repo_root \\ ".") do
    with {:ok, url} <- remote_url(repo_root) do
      name =
        url
        |> String.replace(~r{\.git$}, "")
        |> String.split("/")
        |> Enum.take(-2)
        |> Enum.join("/")

      {:ok, name}
    end
  end

  def current_branch(repo_root \\ ".") do
    case System.cmd("git", ["-C", repo_root, "rev-parse", "--abbrev-ref", "HEAD"], stderr_to_stdout: true) do
      {branch, 0} -> {:ok, String.trim(branch)}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def default_branch(repo_root \\ ".") do
    case System.cmd("git", ["-C", repo_root, "symbolic-ref", "refs/remotes/origin/HEAD", "--short"],
           stderr_to_stdout: true
         ) do
      {ref, 0} ->
        branch = ref |> String.trim() |> String.replace("origin/", "")
        {:ok, branch}

      _ ->
        {:ok, "main"}
    end
  end

  def diff(repo_root, base_branch) do
    case System.cmd("git", ["-C", repo_root, "diff", "#{base_branch}...HEAD"], stderr_to_stdout: true) do
      {diff, 0} -> {:ok, diff}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def worktree_list(repo_root \\ ".") do
    case System.cmd("git", ["-C", repo_root, "worktree", "list", "--porcelain"], stderr_to_stdout: true) do
      {output, 0} -> {:ok, parse_worktree_list(output)}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  defp parse_worktree_list(output) do
    output
    |> String.split("\n\n", trim: true)
    |> Enum.map(fn block ->
      lines = String.split(block, "\n", trim: true)

      Enum.reduce(lines, %{}, fn line, acc ->
        cond do
          String.starts_with?(line, "worktree ") ->
            Map.put(acc, :path, String.trim_leading(line, "worktree "))

          String.starts_with?(line, "branch ") ->
            branch = line |> String.trim_leading("branch ") |> String.replace("refs/heads/", "")
            Map.put(acc, :branch, branch)

          line == "bare" ->
            Map.put(acc, :bare, true)

          line == "detached" ->
            Map.put(acc, :detached, true)

          String.starts_with?(line, "HEAD ") ->
            Map.put(acc, :head, String.trim_leading(line, "HEAD "))

          true ->
            acc
        end
      end)
    end)
    |> Enum.reject(&Map.get(&1, :bare, false))
  end

  def fetch(repo_root \\ ".") do
    System.cmd("git", ["-C", repo_root, "fetch", "--quiet"], stderr_to_stdout: true)
    :ok
  end

  def checkout_new_branch(repo_root, branch_name, base \\ "HEAD") do
    case System.cmd("git", ["-C", repo_root, "checkout", "-b", branch_name, base], stderr_to_stdout: true) do
      {_, 0} -> :ok
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def branch_exists?(repo_root, branch_name) do
    case System.cmd("git", ["-C", repo_root, "rev-parse", "--verify", branch_name], stderr_to_stdout: true) do
      {_, 0} -> true
      _ -> false
    end
  end
end
