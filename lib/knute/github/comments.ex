defmodule Knute.GitHub.Comments do
  @moduledoc "Fetch PR review comments, filter for knute mentions."

  def fetch_pr_comments(pr_number) do
    case System.cmd(
           "gh",
           [
             "pr", "view", to_string(pr_number),
             "--json", "reviewComments,comments",
             "--jq", "[.comments[], .reviewComments[]] | map({id: .id, body: .body, author: .author.login, createdAt: .createdAt})"
           ],
           stderr_to_stdout: true
         ) do
      {output, 0} ->
        comments = Jason.decode!(output, keys: :atoms)
        {:ok, comments}

      {err, _} ->
        {:error, String.trim(err)}
    end
  end

  def knute_comments(pr_number) do
    case fetch_pr_comments(pr_number) do
      {:ok, comments} ->
        filtered =
          comments
          |> Enum.filter(fn c ->
            body = c[:body] || ""
            String.contains?(String.downcase(body), "knute")
          end)

        {:ok, filtered}

      error ->
        error
    end
  end

  def unprocessed_comments(pr_number, processed_ids) do
    case knute_comments(pr_number) do
      {:ok, comments} ->
        unprocessed = Enum.reject(comments, fn c -> c[:id] in processed_ids end)
        {:ok, unprocessed}

      error ->
        error
    end
  end
end
