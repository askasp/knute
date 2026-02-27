defmodule Knute.Lock do
  @moduledoc """
  Cross-machine locking via GitHub issue comments.
  Uses a hidden HTML comment on the issue to mark it as claimed.
  """

  @lock_marker "<!-- knute:lock"
  @lock_label "knute:wip"

  def acquire(issue_number) do
    case check_lock(issue_number) do
      :unlocked ->
        # Add lock comment and label
        hostname = get_hostname()
        timestamp = DateTime.utc_now() |> DateTime.to_iso8601()

        comment_body =
          "#{@lock_marker} {\"machine\":\"#{hostname}\",\"started_at\":\"#{timestamp}\"} -->\n" <>
            "Agent started on `#{hostname}` at #{timestamp}"

        case gh_add_comment(issue_number, comment_body) do
          {:ok, _comment_id} ->
            gh_add_label(issue_number, @lock_label)
            :ok

          error ->
            error
        end

      {:locked, info} ->
        {:error, {:locked, info}}
    end
  end

  def release(issue_number) do
    # Remove the wip label
    gh_remove_label(issue_number, @lock_label)

    # Add a release comment
    hostname = get_hostname()
    timestamp = DateTime.utc_now() |> DateTime.to_iso8601()

    comment_body =
      "#{@lock_marker}:release {\"machine\":\"#{hostname}\",\"released_at\":\"#{timestamp}\"} -->\n" <>
        "Agent finished on `#{hostname}` at #{timestamp}"

    gh_add_comment(issue_number, comment_body)
    :ok
  end

  def locked?(issue_number) do
    case check_lock(issue_number) do
      :unlocked -> false
      {:locked, _} -> true
    end
  end

  defp check_lock(issue_number) do
    # Check if the issue has the wip label
    case gh_issue_labels(issue_number) do
      {:ok, labels} ->
        if @lock_label in labels do
          # Get the lock comment for details
          case get_lock_comment(issue_number) do
            {:ok, info} -> {:locked, info}
            _ -> {:locked, %{machine: "unknown"}}
          end
        else
          :unlocked
        end

      _ ->
        :unlocked
    end
  end

  defp get_lock_comment(issue_number) do
    case System.cmd("gh", [
           "issue", "view", to_string(issue_number),
           "--json", "comments",
           "--jq", ".comments | map(select(.body | startswith(\"#{@lock_marker}\"))) | last | .body"
         ], stderr_to_stdout: true) do
      {body, 0} when body != "" ->
        # Parse the JSON from the lock comment
        case Regex.run(~r/<!-- knute:lock (\{.*?\}) -->/, body) do
          [_, json] ->
            {:ok, Jason.decode!(json, keys: :atoms)}

          _ ->
            {:ok, %{machine: "unknown"}}
        end

      _ ->
        {:error, :no_lock_comment}
    end
  end

  defp gh_add_comment(issue_number, body) do
    case System.cmd("gh", ["issue", "comment", to_string(issue_number), "--body", body],
           stderr_to_stdout: true
         ) do
      {output, 0} -> {:ok, output}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  defp gh_add_label(issue_number, label) do
    System.cmd("gh", ["issue", "edit", to_string(issue_number), "--add-label", label],
      stderr_to_stdout: true
    )

    :ok
  end

  defp gh_remove_label(issue_number, label) do
    System.cmd("gh", ["issue", "edit", to_string(issue_number), "--remove-label", label],
      stderr_to_stdout: true
    )

    :ok
  end

  defp gh_issue_labels(issue_number) do
    case System.cmd("gh", [
           "issue", "view", to_string(issue_number),
           "--json", "labels",
           "--jq", ".labels[].name"
         ], stderr_to_stdout: true) do
      {output, 0} ->
        labels = output |> String.split("\n", trim: true)
        {:ok, labels}

      {err, _} ->
        {:error, String.trim(err)}
    end
  end

  defp get_hostname do
    case :net_adm.localhost() do
      hostname when is_list(hostname) -> to_string(hostname)
      _ -> "unknown"
    end
  end
end
