defmodule Knute.GitTest do
  use ExUnit.Case
  alias Knute.Git

  test "repo_root returns error for non-git directory" do
    assert {:error, _} = Git.repo_root("/tmp")
  end

  test "parse dependencies from issue body" do
    body = """
    This depends on #42 and is blocked by #43.
    After #44 is done, we can start this.
    """

    deps = Knute.GitHub.Issues.parse_dependencies(body)
    assert 42 in deps
    assert 43 in deps
    assert 44 in deps
  end

  test "parse dependencies handles nil body" do
    assert Knute.GitHub.Issues.parse_dependencies(nil) == []
  end
end
