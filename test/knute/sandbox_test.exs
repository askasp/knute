defmodule Knute.SandboxTest do
  use ExUnit.Case
  alias Knute.Sandbox

  test "build_command without bwrap returns raw command" do
    # This test works whether or not bwrap is installed
    {exe, args} = Sandbox.build_command("/tmp/wt", "/tmp/repo", "echo", ["hello"])

    # If bwrap is installed, it wraps the command; otherwise passes through
    if exe == "echo" do
      assert args == ["hello"]
    else
      assert String.ends_with?(exe, "bwrap")
      assert "echo" in args
      assert "hello" in args
    end
  end

  test "build_command includes worktree as rw bind when bwrap available" do
    if System.find_executable("bwrap") do
      # Create temp dirs for the test
      worktree = System.tmp_dir!() |> Path.join("knute_test_wt_#{System.unique_integer([:positive])}")
      repo = System.tmp_dir!() |> Path.join("knute_test_repo_#{System.unique_integer([:positive])}")
      File.mkdir_p!(worktree)
      File.mkdir_p!(repo)

      {exe, args} = Sandbox.build_command(worktree, repo, "ls", ["-la"])

      assert String.ends_with?(exe, "bwrap")
      assert "--bind" in args
      assert worktree in args
      assert "ls" in args
      assert "-la" in args

      File.rm_rf!(worktree)
      File.rm_rf!(repo)
    end
  end
end
